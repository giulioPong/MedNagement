//! Indirizzo del PC quando manca un'uscita predefinita: rete dello studio isolata, con indirizzi
//! messi a mano e nessun router verso l'esterno. Si cercano le schede di rete attive (Wi-Fi o
//! cavo) con un indirizzo privato, lasciando stare quelle virtuali (Hyper-V/WSL, VirtualBox,
//! VMware) che hanno anch'esse indirizzi privati ma non sono raggiungibili dal telefono.

use std::net::Ipv4Addr;

/// Una scheda di rete come la vede la scelta: solo quello che serve per decidere.
#[derive(Debug, Clone)]
pub(super) struct Adapter {
    pub ip: Ipv4Addr,
    /// Wi-Fi o Ethernet (le altre, come loopback e tunnel, non arrivano qui).
    pub physical: bool,
    /// Descrizione del driver, es. "Intel(R) Wi-Fi 6 AX201" o "Hyper-V Virtual Ethernet Adapter".
    pub description: String,
}

/// Prima scheda fisica, non virtuale, con indirizzo privato (nell'ordine di Windows).
pub(super) fn pick(adapters: &[Adapter]) -> Option<Ipv4Addr> {
    adapters
        .iter()
        .find(|a| {
            let d = a.description.to_lowercase();
            a.physical && a.ip.is_private() && !["virtual", "hyper-v", "vmware", "vpn", "tap-"].iter().any(|w| d.contains(w))
        })
        .map(|a| a.ip)
}

#[cfg(windows)]
pub(super) fn private_ipv4() -> Option<Ipv4Addr> {
    pick(&list().unwrap_or_default())
}

#[cfg(not(windows))]
pub(super) fn private_ipv4() -> Option<Ipv4Addr> {
    None
}

/// Schede attive con i loro indirizzi IPv4, da `GetAdaptersAddresses`.
#[cfg(windows)]
fn list() -> Option<Vec<Adapter>> {
    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IF_TYPE_ETHERNET_CSMACD,
        IF_TYPE_IEEE80211, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 16 * 1024;
    // u64 per l'allineamento della struttura; si riprova se le schede sono cambiate nel frattempo
    let mut buf: Vec<u64>;
    let mut tries = 0;
    loop {
        buf = vec![0u64; (size as usize).div_ceil(8)];
        let head = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `buf` è grande almeno `size` byte e allineato a 8; Windows scrive lì la lista.
        let rc = unsafe { GetAdaptersAddresses(u32::from(AF_INET), flags, std::ptr::null(), head, &mut size) };
        match rc {
            NO_ERROR => break,
            ERROR_BUFFER_OVERFLOW if tries < 3 => tries += 1,
            _ => return None,
        }
    }

    let mut out = Vec::new();
    let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !cur.is_null() {
        // SAFETY: nodi della lista scritta da GetAdaptersAddresses dentro `buf`, ancora vivo.
        let a = unsafe { &*cur };
        cur = a.Next;
        if a.OperStatus != IfOperStatusUp {
            continue;
        }
        let physical = a.IfType == IF_TYPE_ETHERNET_CSMACD || a.IfType == IF_TYPE_IEEE80211;
        // SAFETY: stringa UTF-16 terminata da zero (o puntatore nullo) dentro `buf`.
        let description = unsafe { wide(a.Description) };
        let mut u = a.FirstUnicastAddress;
        while !u.is_null() {
            // SAFETY: come sopra; con AF_INET gli indirizzi sono SOCKADDR_IN.
            let ua = unsafe { &*u };
            u = ua.Next;
            let sa = ua.Address.lpSockaddr;
            if sa.is_null() || (ua.Address.iSockaddrLength as usize) < size_of::<SOCKADDR_IN>() {
                continue;
            }
            // SAFETY: lunghezza controllata qui sopra.
            let sin = unsafe { &*sa.cast::<SOCKADDR_IN>() };
            if sin.sin_family != AF_INET {
                continue;
            }
            // SAFETY: S_addr è sempre valido per un IN_ADDR; in memoria è già nell'ordine di rete.
            let ip = Ipv4Addr::from(unsafe { sin.sin_addr.S_un.S_addr }.to_ne_bytes());
            out.push(Adapter { ip, physical, description: description.clone() });
        }
    }
    Some(out)
}

/// # Safety
/// `p` è nullo o punta a una stringa UTF-16 terminata da zero.
#[cfg(windows)]
unsafe fn wide(p: windows_sys::core::PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    // SAFETY: per il contratto della funzione la stringa termina con uno zero.
    unsafe {
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(ip: [u8; 4], physical: bool, description: &str) -> Adapter {
        Adapter { ip: Ipv4Addr::from(ip), physical, description: description.into() }
    }

    #[test]
    fn sceglie_la_scheda_dello_studio_e_non_quelle_virtuali() {
        let list = [
            a([172, 28, 160, 1], true, "Hyper-V Virtual Ethernet Adapter"),
            a([192, 168, 56, 1], true, "VirtualBox Host-Only Ethernet Adapter"),
            a([10, 8, 0, 2], false, "WireGuard Tunnel"),
            a([169, 254, 3, 4], true, "Realtek PCIe GbE Family Controller"),
            a([192, 168, 10, 20], true, "Realtek PCIe GbE Family Controller"),
            a([192, 168, 1, 5], true, "Intel(R) Wi-Fi 6 AX201 160MHz"),
        ];
        assert_eq!(pick(&list), Some(Ipv4Addr::new(192, 168, 10, 20)));
        assert_eq!(pick(&list[..4]), None);
        assert_eq!(pick(&[a([8, 8, 8, 8], true, "Ethernet")]), None);
    }

    /// Sul PC che esegue i test: l'elenco si legge e non va in errore.
    #[cfg(windows)]
    #[test]
    fn elenco_delle_schede_leggibile() {
        assert!(list().is_some());
    }
}

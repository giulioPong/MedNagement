; Agganci dell'installer NSIS di MedNagement (bundle.windows.nsis.installerHooks).
;
; Il disinstallatore di Tauri mostra la casella "Elimina i dati dell'applicazione": se spuntata
; esegue RmDir /r "$APPDATA\com.p0ng.mednagement", cioè cancella l'intero archivio dei pazienti
; (documenti cifrati, database, chiave di recupero, copie interne). Un clic distratto durante una
; reinstallazione basterebbe a perdere tutto, e l'obbligo di conservazione della documentazione
; clinica è di anni. Qui la scelta viene azzerata PRIMA del codice che cancella: il disinstallatore
; toglie solo il programma, mai i dati. Se la casella era spuntata, si spiega dove sono rimasti.

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    MessageBox MB_OK|MB_ICONINFORMATION \
      "L'archivio dei pazienti NON viene cancellato: documenti, schede e registro restano sul computer, cifrati, nella cartella$\r$\n$\r$\n$APPDATA\${BUNDLEID}$\r$\n$\r$\nReinstallando MedNagement li ritroverai. Per eliminarli davvero, fai prima un backup e poi cancella quella cartella a mano." \
      /SD IDOK
  ${EndIf}
  ; mai cancellare i dati, qualunque cosa sia stata spuntata (anche in modalità silenziosa)
  StrCpy $DeleteAppDataCheckboxState 0
!macroend

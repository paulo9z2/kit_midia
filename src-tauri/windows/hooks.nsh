; Ganchos do instalador NSIS do KitMidia (adaptados do Rayclip 0.1.80).
;
; 1. PREINSTALL: fecha o KitMidia em execucao. Sem isso o arquivo
;    kitmidia.exe esta em uso e a troca falha. Como o app roda elevado, quem
;    precisa de elevacao e o instalador — por isso o installMode e perMachine
;    no tauri.conf.json (UAC na entrada).
; 2. POSTINSTALL: liga "iniciar com o Windows" usando o proprio app
;    (--iniciar-com-windows), que cria a tarefa agendada elevada (schtasks),
;    e registra o menu de contexto do Explorer.
;    Falha aqui nao derruba a instalacao.
; 3. PREUNINSTALL: desliga o logon, tira o menu de contexto e encerra o app.
;    Sem isso sobra uma tarefa agendada apontando para um executavel que nao
;    existe mais.
;
; Atencao: este arquivo e NSIS, nao shell. Edite a mao; ferramentas que
; reescrevem o arquivo podem estragar os escapes das barras invertidas.

; Menu de contexto do Explorer: botao direito > "Converter com KitMidia".
; Por extensao, em HKLM (por maquina, igual ao perMachine). No Windows 11
; aparece em "Mostrar mais opcoes".
!macro KITMIDIA_CTX_ADD EXT
  WriteRegStr HKLM "Software\Classes\SystemFileAssociations\${EXT}\shell\KitMidia" "" "Converter com KitMidia"
  WriteRegStr HKLM "Software\Classes\SystemFileAssociations\${EXT}\shell\KitMidia" "Icon" "$INSTDIR\kitmidia.exe,0"
  WriteRegStr HKLM "Software\Classes\SystemFileAssociations\${EXT}\shell\KitMidia\command" "" '"$INSTDIR\kitmidia.exe" "%1"'
!macroend

!macro KITMIDIA_CTX_DEL EXT
  DeleteRegKey HKLM "Software\Classes\SystemFileAssociations\${EXT}\shell\KitMidia"
!macroend

!macro NSIS_HOOK_PREINSTALL
  DetailPrint "Fechando o KitMidia em execucao..."
  ; /IM fecha todas as instancias; /F e necessario porque o app roda elevado.
  nsExec::ExecToLog 'taskkill /IM kitmidia.exe /F'
  Pop $0
  ; Um respiro para o Windows liberar o arquivo antes de copiar por cima.
  Sleep 900
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Ligando o KitMidia junto com o Windows..."
  ExecWait '"$INSTDIR\kitmidia.exe" --iniciar-com-windows'

  DetailPrint "Registrando o menu de contexto do Explorer..."
  !insertmacro KITMIDIA_CTX_ADD .jpg
  !insertmacro KITMIDIA_CTX_ADD .jpeg
  !insertmacro KITMIDIA_CTX_ADD .png
  !insertmacro KITMIDIA_CTX_ADD .webp
  !insertmacro KITMIDIA_CTX_ADD .mp3
  !insertmacro KITMIDIA_CTX_ADD .wav
  !insertmacro KITMIDIA_CTX_ADD .flac
  !insertmacro KITMIDIA_CTX_ADD .ogg
  !insertmacro KITMIDIA_CTX_ADD .m4a
  !insertmacro KITMIDIA_CTX_ADD .opus
  !insertmacro KITMIDIA_CTX_ADD .mp4
  !insertmacro KITMIDIA_CTX_ADD .mkv
  !insertmacro KITMIDIA_CTX_ADD .avi
  !insertmacro KITMIDIA_CTX_ADD .mov
  !insertmacro KITMIDIA_CTX_ADD .webm
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Desinstalar tambem tira o app do logon: senao sobra uma tarefa agendada
  ; apontando para um executavel que nao existe mais.
  ExecWait '"$INSTDIR\kitmidia.exe" --remover-do-inicio'
  nsExec::ExecToLog 'schtasks /Delete /TN KitMidia /F'
  Pop $0
  nsExec::ExecToLog 'taskkill /IM kitmidia.exe /F'
  Pop $0

  ; Tira o menu de contexto do Explorer.
  !insertmacro KITMIDIA_CTX_DEL .jpg
  !insertmacro KITMIDIA_CTX_DEL .jpeg
  !insertmacro KITMIDIA_CTX_DEL .png
  !insertmacro KITMIDIA_CTX_DEL .webp
  !insertmacro KITMIDIA_CTX_DEL .mp3
  !insertmacro KITMIDIA_CTX_DEL .wav
  !insertmacro KITMIDIA_CTX_DEL .flac
  !insertmacro KITMIDIA_CTX_DEL .ogg
  !insertmacro KITMIDIA_CTX_DEL .m4a
  !insertmacro KITMIDIA_CTX_DEL .opus
  !insertmacro KITMIDIA_CTX_DEL .mp4
  !insertmacro KITMIDIA_CTX_DEL .mkv
  !insertmacro KITMIDIA_CTX_DEL .avi
  !insertmacro KITMIDIA_CTX_DEL .mov
  !insertmacro KITMIDIA_CTX_DEL .webm
  Sleep 700
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend

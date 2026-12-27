; What the Windows installer does with the types of file, for today's app (installerHooks in
; tauri.windows.conf.json) and for the one in Rust (scripts/app-nuova/pacchetto-altri.ts).
;
; The template has no rank: it makes Lettera the default of every association it is given, so it is
; given none, and all is done here. Lettera is the default for Markdown only. The others are offered
; in "Open with", or a double click on a .bat would open its text instead of running it. Until 0.2.93
; Lettera took them all: they go back to what they were. The classes keep the old names, for who had
; chosen Lettera for them in Windows.
;
; The lists are those of tauri.conf.json: a test keeps them the same.

!macro LETTERA_MARKDOWN DO
  !insertmacro ${DO} "md" "Markdown Document"
  !insertmacro ${DO} "markdown" "Markdown Document"
  !insertmacro ${DO} "mdown" "Markdown Document"
  !insertmacro ${DO} "mkd" "Markdown Document"
!macroend

!macro LETTERA_OTHERS DO
  !insertmacro ${DO} "txt" "Plain Text and Source Code"
  !insertmacro ${DO} "text" "Plain Text and Source Code"
  !insertmacro ${DO} "mdx" "Plain Text and Source Code"
  !insertmacro ${DO} "log" "Plain Text and Source Code"
  !insertmacro ${DO} "csv" "Plain Text and Source Code"
  !insertmacro ${DO} "tsv" "Plain Text and Source Code"
  !insertmacro ${DO} "ini" "Plain Text and Source Code"
  !insertmacro ${DO} "conf" "Plain Text and Source Code"
  !insertmacro ${DO} "cfg" "Plain Text and Source Code"
  !insertmacro ${DO} "env" "Plain Text and Source Code"
  !insertmacro ${DO} "properties" "Plain Text and Source Code"
  !insertmacro ${DO} "bat" "Plain Text and Source Code"
  !insertmacro ${DO} "cmd" "Plain Text and Source Code"
  !insertmacro ${DO} "ps1" "Plain Text and Source Code"
  !insertmacro ${DO} "sh" "Plain Text and Source Code"
  !insertmacro ${DO} "bash" "Plain Text and Source Code"
  !insertmacro ${DO} "zsh" "Plain Text and Source Code"
  !insertmacro ${DO} "fish" "Plain Text and Source Code"
  !insertmacro ${DO} "py" "Plain Text and Source Code"
  !insertmacro ${DO} "c" "Plain Text and Source Code"
  !insertmacro ${DO} "h" "Plain Text and Source Code"
  !insertmacro ${DO} "cpp" "Plain Text and Source Code"
  !insertmacro ${DO} "cc" "Plain Text and Source Code"
  !insertmacro ${DO} "cxx" "Plain Text and Source Code"
  !insertmacro ${DO} "hpp" "Plain Text and Source Code"
  !insertmacro ${DO} "hh" "Plain Text and Source Code"
  !insertmacro ${DO} "rs" "Plain Text and Source Code"
  !insertmacro ${DO} "go" "Plain Text and Source Code"
  !insertmacro ${DO} "java" "Plain Text and Source Code"
  !insertmacro ${DO} "kt" "Plain Text and Source Code"
  !insertmacro ${DO} "js" "Plain Text and Source Code"
  !insertmacro ${DO} "mjs" "Plain Text and Source Code"
  !insertmacro ${DO} "cjs" "Plain Text and Source Code"
  !insertmacro ${DO} "jsx" "Plain Text and Source Code"
  !insertmacro ${DO} "ts" "Plain Text and Source Code"
  !insertmacro ${DO} "tsx" "Plain Text and Source Code"
  !insertmacro ${DO} "json" "Plain Text and Source Code"
  !insertmacro ${DO} "jsonc" "Plain Text and Source Code"
  !insertmacro ${DO} "yaml" "Plain Text and Source Code"
  !insertmacro ${DO} "yml" "Plain Text and Source Code"
  !insertmacro ${DO} "toml" "Plain Text and Source Code"
  !insertmacro ${DO} "xml" "Plain Text and Source Code"
  !insertmacro ${DO} "svg" "Plain Text and Source Code"
  !insertmacro ${DO} "plist" "Plain Text and Source Code"
  !insertmacro ${DO} "css" "Plain Text and Source Code"
  !insertmacro ${DO} "scss" "Plain Text and Source Code"
  !insertmacro ${DO} "less" "Plain Text and Source Code"
  !insertmacro ${DO} "sql" "Plain Text and Source Code"
  !insertmacro ${DO} "html" "Plain Text and Source Code"
  !insertmacro ${DO} "htm" "Plain Text and Source Code"
  !insertmacro ${DO} "php" "Plain Text and Source Code"
  !insertmacro ${DO} "rb" "Plain Text and Source Code"
  !insertmacro ${DO} "lua" "Plain Text and Source Code"
  !insertmacro ${DO} "swift" "Plain Text and Source Code"
  !insertmacro ${DO} "r" "Plain Text and Source Code"
  !insertmacro ${DO} "pl" "Plain Text and Source Code"
  !insertmacro ${DO} "rtf" "Rich Text Document"
  !insertmacro ${DO} "docx" "Rich Text Document"
  !insertmacro ${DO} "odt" "Rich Text Document"
!macroend

; Gives a type back to what opened it before Lettera, if it is still there and nothing else has taken
; the type meanwhile. That is in "_backup", but in the past an update wrote Lettera itself there, and
; an empty default hides the one of all the users.
!macro LETTERA_GIVE_BACK EXT CLASS
  ClearErrors
  ReadRegStr $R1 SHCTX "Software\Classes\.${EXT}" "${CLASS}_backup"
  ${IfNot} ${Errors}
    ReadRegStr $R0 SHCTX "Software\Classes\.${EXT}" ""
    ${If} $R0 == ""
    ${OrIf} $R0 == "${CLASS}"
      StrCpy $R2 ""
      ${If} $R1 != ""
      ${AndIf} $R1 != "${CLASS}"
        EnumRegKey $R2 HKCU "Software\Classes\$R1" 0
        ${If} $R2 == ""
          EnumRegKey $R2 HKLM "Software\Classes\$R1" 0
        ${EndIf}
      ${EndIf}
      ${If} $R2 == ""
        DeleteRegValue SHCTX "Software\Classes\.${EXT}" ""
      ${Else}
        WriteRegStr SHCTX "Software\Classes\.${EXT}" "" "$R1"
      ${EndIf}
    ${EndIf}
    DeleteRegValue SHCTX "Software\Classes\.${EXT}" "${CLASS}_backup"
    DeleteRegKey /ifempty SHCTX "Software\Classes\.${EXT}"
  ${EndIf}
  ClearErrors
!macroend

!macro LETTERA_TAKE EXT CLASS
  !insertmacro LETTERA_GIVE_BACK "${EXT}" "${CLASS}"
  ReadRegStr $R0 SHCTX "Software\Classes\.${EXT}" ""
  WriteRegStr SHCTX "Software\Classes\.${EXT}" "${CLASS}_backup" "$R0"
  WriteRegStr SHCTX "Software\Classes\.${EXT}" "" "${CLASS}"
  ClearErrors
!macroend

!macro LETTERA_OFFER EXT CLASS
  !insertmacro LETTERA_GIVE_BACK "${EXT}" "${CLASS}"
  WriteRegStr SHCTX "Software\Classes\.${EXT}\OpenWithProgids" "${CLASS}" ""
!macroend

!macro LETTERA_WITHDRAW EXT CLASS
  DeleteRegValue SHCTX "Software\Classes\.${EXT}\OpenWithProgids" "${CLASS}"
  DeleteRegKey /ifempty SHCTX "Software\Classes\.${EXT}\OpenWithProgids"
  DeleteRegKey /ifempty SHCTX "Software\Classes\.${EXT}"
!macroend

!macro LETTERA_CLASS CLASS
  WriteRegStr SHCTX "Software\Classes\${CLASS}" "" "${CLASS}"
  WriteRegStr SHCTX "Software\Classes\${CLASS}\DefaultIcon" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
  WriteRegStr SHCTX "Software\Classes\${CLASS}\shell" "" "open"
  WriteRegStr SHCTX "Software\Classes\${CLASS}\shell\open" "" "Open with ${PRODUCTNAME}"
  WriteRegStr SHCTX "Software\Classes\${CLASS}\shell\open\command" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro LETTERA_CLASS "Markdown Document"
  !insertmacro LETTERA_CLASS "Plain Text and Source Code"
  !insertmacro LETTERA_CLASS "Rich Text Document"
  !insertmacro LETTERA_MARKDOWN LETTERA_TAKE
  ; It was with Markdown until 0.2.93.
  !insertmacro LETTERA_GIVE_BACK "mdx" "Markdown Document"
  !insertmacro LETTERA_OTHERS LETTERA_OFFER
  !insertmacro UPDATEFILEASSOC
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro LETTERA_MARKDOWN LETTERA_GIVE_BACK
  !insertmacro LETTERA_OTHERS LETTERA_WITHDRAW
  DeleteRegKey SHCTX "Software\Classes\Markdown Document"
  DeleteRegKey SHCTX "Software\Classes\Plain Text and Source Code"
  DeleteRegKey SHCTX "Software\Classes\Rich Text Document"
  !insertmacro UPDATEFILEASSOC
!macroend

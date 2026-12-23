#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; argument: ru, en or nothing (next layout)
lang = %1%
if (lang = "ru")
    layout := 0x04190419
else if (lang = "en")
    layout := 0x04090409
else
    layout := 0

if (layout)
    PostMessage, 0x50, 0, %layout%,, A  ; WM_INPUTLANGCHANGEREQUEST
else
    Send, #{Space}

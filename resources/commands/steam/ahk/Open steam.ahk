#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; argument: the rest of the steam:// address
view = %1%
if (view = "")
    view := "open/main"
Run, steam://%view%

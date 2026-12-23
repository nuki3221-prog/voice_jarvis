#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; argument: main or bigpicture
view = %1%
if (view = "")
    view := "main"
Run, steam://open/%view%

#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; the default browser opens the address
url = %1%
Run, %url%

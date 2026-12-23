#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; argument: a folder inside the app folder, nothing - the app folder itself
folder = %1%
Run, %A_ScriptDir%\..\..\..\..\%folder%

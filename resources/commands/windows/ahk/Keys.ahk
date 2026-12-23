#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; presses the keys in the active window, for example ^c
keys = %1%
SendInput, %keys%

#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; types the text in the active window
text = %1%
SendInput, {Text}%text%

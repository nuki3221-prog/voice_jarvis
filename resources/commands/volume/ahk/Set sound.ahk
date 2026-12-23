#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; argument: 50 - exact level, +10 / -10 - change
level = %1%
SoundSet, 0,, Mute
SoundSet, %level%

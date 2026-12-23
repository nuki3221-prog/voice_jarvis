#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; argument: play, next, prev, stop
action = %1%
if (action = "play")
    Send, {Media_Play_Pause}
else if (action = "next")
    Send, {Media_Next}
else if (action = "prev")
    Send, {Media_Prev}
else if (action = "stop")
    Send, {Media_Stop}

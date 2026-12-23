#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; argument: shutdown, restart, cancel. There is a minute to cancel
action = %1%
if (action = "shutdown")
    Run, shutdown.exe /s /t 60,, Hide
else if (action = "restart")
    Run, shutdown.exe /r /t 60,, Hide
else if (action = "cancel")
    Run, shutdown.exe /a,, Hide

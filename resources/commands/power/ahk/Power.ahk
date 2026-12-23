#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

; arguments: shutdown, restart or cancel; for shutdown also "how many" and "seconds in one",
; without them there is a minute to cancel
action = %1%
amount = %2%
unit = %3%
seconds := amount * unit
if (seconds < 60)
    seconds := 60

if (action = "shutdown")
{
    RunWait, shutdown.exe /a,, Hide UseErrorLevel  ; a new timer replaces the old one
    Run, shutdown.exe /s /t %seconds%,, Hide
}
else if (action = "restart")
    Run, shutdown.exe /r /t 60,, Hide
else if (action = "cancel")
    Run, shutdown.exe /a,, Hide

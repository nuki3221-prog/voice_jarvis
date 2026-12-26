#NoEnv
#NoTrayIcon
#SingleInstance Off
SetWorkingDir %A_ScriptDir%

; arguments: how many, sec / min / hour, what to remind about
amount = %1%
unit = %2%
text = %3%

; several timers may run at once, "cancel" closes them all by this title
DetectHiddenWindows, On
if (amount = "cancel")
{
    own := A_ScriptHwnd
    WinGet, timers, List, %A_ScriptFullPath% ahk_class AutoHotkey
    Loop, %timers%
    {
        id := timers%A_Index%
        if (id != own)
            WinClose, ahk_id %id%
    }
    Notify(timers > 1 ? "Таймер отменён" : "Таймеров нет")
    ExitApp
}

seconds := amount * (unit = "hour" ? 3600 : unit = "min" ? 60 : 1)
if (seconds < 1 || seconds > 86400)
    ExitApp

FormatTime, clock, % TimeAfter(seconds), HH:mm:ss
; the clock of the PC, so that sleep mode does not shift the time
finish := TimeAfter(seconds)
; "what time is it" tells about the timers too
note = %A_Temp%\jarvis-timer-%A_ScriptHwnd%.txt
OnExit("Forget")
StringReplace, about, text, |, %A_Space%, All
FileDelete, %note%
FileAppend, %A_Now%|%finish%|%about%, %note%, UTF-8-RAW
Notify((text = "" ? "Таймер" : "Напоминание «" text "»") " сработает в " clock)

Loop
{
    left := finish
    left -= A_Now, Seconds
    if (left <= 0)
        break
    Sleep, 500
}

; the assistant sees this file and says that the time is up. The ringing goes on after his words
FileAppend, , %A_Temp%\jarvis-timer.done
Gosub, Ring
SetTimer, KeepRinging, -7000
MsgBox, 0x41040, Jarvis, % text = "" ? "Время вышло!" : text, 600
ExitApp

KeepRinging:
    SetTimer, Ring, 1500
return

Ring:
    SoundPlay, *64
return

Forget() {
    global note
    FileDelete, %note%
}

TimeAfter(seconds) {
    time := A_Now
    time += seconds, Seconds
    return time
}
#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

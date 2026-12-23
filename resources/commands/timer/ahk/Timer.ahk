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
Notify((text = "" ? "Таймер" : "Напоминание") " сработает в " clock)

; the clock of the PC, so that sleep mode does not shift the time
finish := TimeAfter(seconds)
Loop
{
    left := finish
    left -= A_Now, Seconds
    if (left <= 0)
        break
    Sleep, 500
}

SetTimer, Ring, 1500
Gosub, Ring
MsgBox, 0x41040, Jarvis, % text = "" ? "Время вышло!" : text, 600
ExitApp

Ring:
    SoundPlay, *64
return

TimeAfter(seconds) {
    time := A_Now
    time += seconds, Seconds
    return time
}
#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; argument: time, timers, date, battery, coin, dice
what = %1%

if (what = "time")
    Notify(A_Hour ":" A_Min Timers("`n"))
else if (what = "timers")
    Notify(SubStr(Timers("`n"), 2) = "" ? "Таймеров нет" : SubStr(Timers("`n"), 2))
else if (what = "date")
{
    FormatTime, date, L0x0419, dddd, d MMMM yyyy
    Notify(date)
}
else if (what = "battery")
{
    VarSetCapacity(status, 12, 0)
    DllCall("GetSystemPowerStatus", "Ptr", &status)
    percent := NumGet(status, 2, "UChar")
    Notify(percent > 100 ? "Батареи нет, питание от сети" : "Заряд: " percent "%")
}
else if (what = "coin")
{
    Random, side, 0, 1
    Notify(side ? "Орёл" : "Решка")
}
else if (what = "dice")
{
    Random, value, 1, 6
    Notify("Выпало: " value)
}
ExitApp  ; a window keeps the script running

; the running timers, see Timer.ahk: when started, when it ends, what about
Timers(before) {
    result := ""
    Loop, Files, %A_Temp%\jarvis-timer-*.txt
    {
        FileRead, note, *P65001 %A_LoopFileFullPath%
        StringSplit, part, note, |
        passed := A_Now
        passed -= part1, Seconds
        left := part2
        left -= A_Now, Seconds
        if (part0 < 3 || left <= 0)
            continue
        result .= before (part3 = "" ? "Таймер" : part3) ": прошло " Span(passed) ", осталось " Span(left)
    }
    return result
}

Span(seconds) {
    if (seconds < 60)
        return seconds " с"
    minutes := Round(seconds / 60)
    return minutes < 60 ? minutes " мин" : minutes // 60 " ч " Mod(minutes, 60) " мин"
}

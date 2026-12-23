#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; argument: time, date, battery, coin, dice
what = %1%

if (what = "time")
    Notify(A_Hour ":" A_Min)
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

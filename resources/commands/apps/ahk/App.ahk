#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\_apps.ahk

; open:  App.ahk open "Name|Other name" [address if the program is not installed]
; close: App.ahk close "a.exe|b.exe" - asks nicely, the program may offer to save the work
; quit:  App.ahk quit "a.exe|b.exe"  - for those that hide in the tray instead of closing
action = %1%
names = %2%
fallback = %3%

if (action = "open")
{
    target := FindApp(names)
    if (target = "")
        target := fallback
    if (target = "")
    {
        StringSplit, name, names, |
        Notify("Программа не найдена: " name1)
        ExitApp
    }
    Run, %target%,, UseErrorLevel
    ExitApp
}

Loop, Parse, names, |
{
    GroupAdd, targets, ahk_exe %A_LoopField%
}
WinClose, ahk_group targets

if (action = "quit")
{
    Sleep, 1500
    Loop, Parse, names, |
    {
        exe := A_LoopField
        Loop, 20
        {
            Process, Close, %exe%
            if (!ErrorLevel)
                break
        }
    }
}

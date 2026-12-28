#NoEnv
#NoTrayIcon
#SingleInstance Off
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\_apps.ahk

; open:  App.ahk open "Name|Other name" [address if the program is not installed]
; close: App.ahk close "a.exe|b.exe" - asks nicely, the program may offer to save the work
; say:   App.ahk say "text" - a short message in the corner
; quit:  App.ahk quit "a.exe|b.exe"  - for those that hide in the tray instead of closing
action = %1%
names = %2%
fallback = %3%

if (action = "say")
{
    Notify(names)
    ExitApp
}

if (action = "open")
{
    target := FindApp(names)
    if (target = "")
        target := fallback
    if (target = "")
    {
        StringSplit, name, names, |
        NotifyLater("Программа не найдена: " name1)
        ExitApp, 2
    }
    if (DryRun("open " target))
        ExitApp
    Run, %target%,, UseErrorLevel
    ExitApp, % ErrorLevel ? 1 : 0
}

Loop, Parse, names, |
{
    GroupAdd, targets, ahk_exe %A_LoopField%
}
WinClose, ahk_group targets

; Clock, Camera and other Store apps live inside a frame of another process
WinGet, frames, List, ahk_class ApplicationFrameWindow
Loop, %frames%
{
    frame := frames%A_Index%
    WinGet, children, ControlListHwnd, ahk_id %frame%
    Loop, Parse, children, `n
    {
        WinGet, exe, ProcessName, ahk_id %A_LoopField%
        if (exe != "" && InStr("|" names "|", "|" exe "|"))
        {
            WinClose, ahk_id %frame%
            break
        }
    }
}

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
ExitApp  ; a script with windows does not end by itself

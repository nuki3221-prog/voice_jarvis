#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; first argument: what to do. Exit code 0: done
action = %1%
value = %2%
if (DryRun("tool " action " " value))
    ExitApp

if (action = "brightness")
{
    ; monitors are controlled by Twinkle Tray, Windows itself can do it only with a laptop
    EnvGet, local, LOCALAPPDATA
    tray := local "\Programs\twinkle-tray\Twinkle Tray.exe"
    if (!FileExist(tray))
    {
        NotifyLater("Для яркости нужна программа Twinkle Tray")
        ExitApp, 2
    }
    if value not between -100 and 100
        ExitApp, 1
    how := RegExMatch(value, "^[+-]") ? "--Offset=" LTrim(value, "+") : "--Set=" value
    Run, "%tray%" --All %how%,, UseErrorLevel
    ExitApp, % ErrorLevel ? 1 : 0
}

if (action = "clipboard")
{
    Clipboard := ""
    ExitApp
}

if (action = "explorer")
{
    ; Windows starts it again by itself, unless it is asked to stay closed
    RunWait, taskkill /f /im explorer.exe,, Hide UseErrorLevel
    Sleep, 1500
    Process, Exist, explorer.exe
    if (!ErrorLevel)
        Run, explorer.exe
    ExitApp
}

if (action = "last")
{
    RegRead, folder, HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders, {374DE290-123F-4565-9164-39C4925E467B}
    Transform, folder, Deref, %folder%
    newest := "", when := 0
    Loop, Files, %folder%\*, FD
    {
        if A_LoopFileExt in tmp,crdownload,part,ini
            continue
        if (A_LoopFileTimeCreated > when)
            newest := A_LoopFileFullPath, when := A_LoopFileTimeCreated
    }
    if (newest = "")
    {
        NotifyLater("В загрузках ничего нет")
        ExitApp, 2
    }
    Run, explorer.exe /select`,"%newest%"
    ExitApp
}

; the rest is about the active window, but never the desktop or the taskbar
WinGet, window, ID, A
WinGetClass, class, ahk_id %window%
if (window = "")
    ExitApp, 1
if class in Progman,WorkerW,Shell_TrayWnd
    ExitApp, 1

if (action = "top")
{
    WinSet, AlwaysOnTop, Toggle, ahk_id %window%
    WinGet, style, ExStyle, ahk_id %window%
    NotifyLater(style & 0x8 ? "Окно закреплено поверх всех" : "Окно откреплено")
}
else if (action = "center")
{
    WinRestore, ahk_id %window%
    WinGetPos,,, width, height, ahk_id %window%
    SysGet, monitor, MonitorWorkArea
    WinMove, ahk_id %window%,, % (monitorLeft + monitorRight - width) // 2, % (monitorTop + monitorBottom - height) // 2
}
else if (action = "others")
{
    WinGet, all, List
    Loop, %all%
    {
        id := all%A_Index%
        WinGetTitle, title, ahk_id %id%
        WinGet, style, Style, ahk_id %id%
        WinGet, ex, ExStyle, ahk_id %id%
        ; a usual window with a title and a minimize button
        if (id != window && title != "" && (style & 0x20000) && !(ex & 0x80))
            WinMinimize, ahk_id %id%
    }
    WinActivate, ahk_id %window%
}
else
    ExitApp, 1
ExitApp

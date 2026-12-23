#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; starts Spotify if it is closed and presses "play"
if (!IsRunning("Spotify.exe"))
{
    target := FindApp("Spotify")
    if (target != "")
    {
        Run, %target%,, UseErrorLevel
        WinWait, ahk_exe Spotify.exe,, 15
        Sleep, 4000
    }
}
Send, {Media_Play_Pause}
ExitApp  ; a script with windows does not end by itself

#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%
SetTitleMatchMode, 2

; argument "bigpicture": close Steam only if its Big Picture (the game mode) is open
only = %1%
; the title is translated, but these two words stay in it
bigPicture := "Big Picture ahk_exe steamwebhelper.exe"

if (only = "bigpicture") {
    WinWait, %bigPicture%,, 2       ; it may be still opening
    if (ErrorLevel) {
        CoordMode, ToolTip, Screen
        ToolTip, Игровой режим не открыт, % A_ScreenWidth // 2 - 80, % A_ScreenHeight // 2
        Sleep, 2500
        ExitApp
    }
}

; steam:// addresses would start Steam if it is not running
Process, Exist, steam.exe
if (!ErrorLevel)
    ExitApp

if WinExist(bigPicture) {
    Run, steam://close/bigpicture
    WinWaitClose, %bigPicture%,, 6
    if (ErrorLevel) {
        WinClose, %bigPicture%
        WinWaitClose, %bigPicture%,, 3
    }
}

RegRead, steam, HKCU\Software\Valve\Steam, SteamExe
if (steam != "" && FileExist(steam))
    Run, "%steam%" -shutdown
else
    Run, steam://exit

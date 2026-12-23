#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; argument: connect or disconnect. OpenVPN GUI, the first saved connection
action = %1%
gui := A_ProgramFiles "\OpenVPN\bin\openvpn-gui.exe"
if (!FileExist(gui))
{
    Notify("OpenVPN не установлен")
    ExitApp
}

if (action = "disconnect")
{
    Run, "%gui%" --command disconnect_all
    ExitApp
}

EnvGet, profile, USERPROFILE
for i, folder in [profile "\OpenVPN\config", A_ProgramFiles "\OpenVPN\config", A_ProgramFiles "\OpenVPN\config-auto"]
{
    Loop, Files, %folder%\*.ovpn, R
    {
        Run, "%gui%" --connect "%A_LoopFileName%"
        ExitApp
    }
}
Notify("В OpenVPN нет ни одного подключения")
ExitApp  ; a window keeps the script running

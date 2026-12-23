#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; argument: headphones or speakers. Makes such a connected device the default one
wanted = %1%
SetRegView, 64
root := "SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render"

found := ""
Loop, Reg, HKEY_LOCAL_MACHINE\%root%, K
{
    guid := A_LoopRegName
    RegRead, state, HKEY_LOCAL_MACHINE\%root%\%guid%, DeviceState
    if (state != 1)  ; not connected or disabled
        continue
    props := root "\" guid "\Properties"
    RegRead, form, HKEY_LOCAL_MACHINE\%props%, {1da5d803-d492-4edd-8c23-e0c0ffee7f0e}`,0
    RegRead, name, HKEY_LOCAL_MACHINE\%props%, {a45c254e-df1c-4efd-8020-67d146a850e0}`,2

    ; 1 - speakers, 3 - headphones, 5 - headset
    isHeadphones := (form = 3 || form = 5 || RegExMatch(name, "i)наушник|headphone|headset|гарнитур"))
    if (wanted = "headphones" ? isHeadphones : (form = 1 && !isHeadphones))
    {
        found := guid
        break
    }
}

if (found = "")
{
    Notify(wanted = "headphones" ? "Наушники не найдены" : "Колонки не найдены")
    ExitApp
}

; IPolicyConfig::SetDefaultEndpoint, the same as the choice in the sound settings
policy := ComObjCreate("{870af99c-171d-4f9e-af0d-e63df40c2bc9}", "{f8679f50-850a-41cf-9c72-430f290290c8}")
id := "{0.0.0.00000000}." found
Loop, 3
    DllCall(NumGet(NumGet(policy + 0) + 13 * A_PtrSize), "Ptr", policy, "WStr", id, "UInt", A_Index - 1)
ObjRelease(policy)
Notify("Звук: " name)
ExitApp  ; a window keeps the script running

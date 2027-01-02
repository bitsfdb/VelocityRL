!macro NSIS_HOOK_PREINSTALL
  DetailPrint "Checking for running VelocityRL processes..."
  ; An update is started by the app itself, so there is nothing to ask.
  StrCmp $UpdateMode 1 vrl_kill_proc
  nsExec::ExecToStack 'cmd /c "tasklist /FI \"IMAGENAME eq VelocityRL.exe\" /NH | findstr /I /C:\"VelocityRL.exe\""'
  Pop $0
  Pop $1
  ${If} $0 == 0
    MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "VelocityRL is currently running. Click OK to close it and continue installation, or Cancel to abort." IDOK vrl_kill_proc IDCANCEL vrl_abort_install
  ${EndIf}

  nsExec::ExecToStack 'cmd /c "tasklist /FI \"IMAGENAME eq velocity-rl.exe\" /NH | findstr /I /C:\"velocity-rl.exe\""'
  Pop $0
  Pop $1
  ${If} $0 == 0
    MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "VelocityRL is currently running. Click OK to close it and continue installation, or Cancel to abort." IDOK vrl_kill_proc IDCANCEL vrl_abort_install
    Goto vrl_done_proc
  ${EndIf}
  Goto vrl_done_proc

vrl_kill_proc:
  DetailPrint "Stopping running VelocityRL processes..."
  nsExec::Exec 'taskkill /F /IM velocity-rl.exe /T'
  nsExec::Exec 'taskkill /F /IM VelocityRL.exe /T'
  Sleep 1000
  Goto vrl_done_proc

vrl_abort_install:
  Abort

vrl_done_proc:
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Cleaning up legacy VelocityRL certificates..."
  nsExec::Exec 'certutil -f -delstore Root 38A28A81A89A71CA078369073BD2F0597422983C'
  nsExec::Exec 'certutil -user -f -delstore Root 38A28A81A89A71CA078369073BD2F0597422983C'
  nsExec::Exec 'certutil -f -delstore Root 3AF665291A560DFE85D68950AF29FA588B567ACE'
  nsExec::Exec 'certutil -user -f -delstore Root 3AF665291A560DFE85D68950AF29FA588B567ACE'
  nsExec::Exec 'certutil -f -delstore Root E3BD3E2AFB6D30FC8B6DC87752CA68E73A648E76'
  nsExec::Exec 'certutil -user -f -delstore Root E3BD3E2AFB6D30FC8B6DC87752CA68E73A648E76'
  nsExec::Exec 'certutil -f -delstore Root CFFF312D754F62344E30E11D128CDB1F35CF8FC8'
  nsExec::Exec 'certutil -user -f -delstore Root CFFF312D754F62344E30E11D128CDB1F35CF8FC8'
  nsExec::Exec 'certutil -f -delstore Root 290193877074751336AECEE8554F0D065F8F11CE'
  nsExec::Exec 'certutil -user -f -delstore Root 290193877074751336AECEE8554F0D065F8F11CE'
  nsExec::Exec 'certutil -f -delstore Root 0A5340B975F5AD3E8B7B9382C9CF8B37BAAF7EC8'
  nsExec::Exec 'certutil -user -f -delstore Root 0A5340B975F5AD3E8B7B9382C9CF8B37BAAF7EC8'

  DetailPrint "Installing VelocityRL CA, CRL, and Multi-Domain Leaf Certificates..."
  ${If} ${FileExists} "$INSTDIR\psynet_proxy\velocityrl_ca.crt"
    nsExec::Exec 'certutil -f -addstore Root "$INSTDIR\psynet_proxy\velocityrl_ca.crt"'
    nsExec::Exec 'certutil -user -f -addstore Root "$INSTDIR\psynet_proxy\velocityrl_ca.crt"'
    nsExec::Exec 'certutil -f -addstore CA "$INSTDIR\psynet_proxy\velocityrl_ca.crt"'
    nsExec::Exec 'certutil -user -f -addstore CA "$INSTDIR\psynet_proxy\velocityrl_ca.crt"'
  ${EndIf}

  ${If} ${FileExists} "$INSTDIR\psynet_proxy\velocityrl.crl"
    nsExec::Exec 'certutil -f -addstore Root "$INSTDIR\psynet_proxy\velocityrl.crl"'
    nsExec::Exec 'certutil -user -f -addstore Root "$INSTDIR\psynet_proxy\velocityrl.crl"'
    nsExec::Exec 'certutil -f -addstore CA "$INSTDIR\psynet_proxy\velocityrl.crl"'
    nsExec::Exec 'certutil -user -f -addstore CA "$INSTDIR\psynet_proxy\velocityrl.crl"'
  ${EndIf}

  ${If} ${FileExists} "$INSTDIR\psynet_proxy\leaf_config.psynet.gg.crt"
    nsExec::Exec 'certutil -f -addstore Root "$INSTDIR\psynet_proxy\leaf_config.psynet.gg.crt"'
    nsExec::Exec 'certutil -user -f -addstore Root "$INSTDIR\psynet_proxy\leaf_config.psynet.gg.crt"'
    nsExec::Exec 'certutil -f -addstore CA "$INSTDIR\psynet_proxy\leaf_config.psynet.gg.crt"'
    nsExec::Exec 'certutil -user -f -addstore CA "$INSTDIR\psynet_proxy\leaf_config.psynet.gg.crt"'
  ${EndIf}

  ${If} ${FileExists} "$INSTDIR\psynet_proxy\leaf_epic.crt"
    nsExec::Exec 'certutil -f -addstore Root "$INSTDIR\psynet_proxy\leaf_epic.crt"'
    nsExec::Exec 'certutil -user -f -addstore Root "$INSTDIR\psynet_proxy\leaf_epic.crt"'
    nsExec::Exec 'certutil -f -addstore CA "$INSTDIR\psynet_proxy\leaf_epic.crt"'
    nsExec::Exec 'certutil -user -f -addstore CA "$INSTDIR\psynet_proxy\leaf_epic.crt"'
  ${EndIf}

  DetailPrint "Configuring WinINet certificate revocation policy..."
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Internet Settings" "CertificateRevocation" 0
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Internet Settings" "CertificateRevocation" 0
  WriteRegDWORD HKLM "SOFTWARE\Policies\Microsoft\Windows\CurrentVersion\Internet Settings" "CertificateRevocation" 0
  WriteRegDWORD HKLM "SOFTWARE\Policies\Microsoft\Windows\CurrentVersion\Internet Settings" "Security_HKLM_only" 1
  WriteRegDWORD HKLM "SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Internet Settings" "CertificateRevocation" 0
  WriteRegDWORD HKU ".DEFAULT\Software\Microsoft\Windows\CurrentVersion\Internet Settings" "CertificateRevocation" 0

  StrCpy $0 0
  vrl_loop_users:
    EnumRegKey $1 HKU "" $0
    StrCmp $1 "" vrl_done_users
    IntOp $0 $0 + 1
    WriteRegDWORD HKU "$1\Software\Microsoft\Windows\CurrentVersion\Internet Settings" "CertificateRevocation" 0
    Goto vrl_loop_users
  vrl_done_users:
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "Removing VelocityRL Certificates from Windows Certificate Stores..."
  nsExec::Exec 'powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-ChildItem Cert:\LocalMachine\Root, Cert:\CurrentUser\Root, Cert:\LocalMachine\CA, Cert:\CurrentUser\CA -ErrorAction SilentlyContinue | Where-Object { $_.Subject -like \"*VelocityRL*\" -or $_.Issuer -like \"*VelocityRL*\" -or $_.Subject -like \"*config.psynet.gg*\" -or $_.Subject -like \"*ws.rlpp.psynet.gg*\" } | Remove-Item -Force -ErrorAction SilentlyContinue"'
  ; All known CA thumbprints
  nsExec::Exec 'certutil -f -delstore Root 05969B177719D7613DBED10B7FBE4A0DD846EB7A'
  nsExec::Exec 'certutil -user -f -delstore Root 05969B177719D7613DBED10B7FBE4A0DD846EB7A'
  nsExec::Exec 'certutil -f -delstore CA 05969B177719D7613DBED10B7FBE4A0DD846EB7A'
  nsExec::Exec 'certutil -user -f -delstore CA 05969B177719D7613DBED10B7FBE4A0DD846EB7A'
  nsExec::Exec 'certutil -f -delstore Root 38A28A81A89A71CA078369073BD2F0597422983C'
  nsExec::Exec 'certutil -user -f -delstore Root 38A28A81A89A71CA078369073BD2F0597422983C'
  ; Old leaf thumbprints
  nsExec::Exec 'certutil -f -delstore Root 3AF665291A560DFE85D68950AF29FA588B567ACE'
  nsExec::Exec 'certutil -user -f -delstore Root 3AF665291A560DFE85D68950AF29FA588B567ACE'
  nsExec::Exec 'certutil -f -delstore CA 3AF665291A560DFE85D68950AF29FA588B567ACE'
  nsExec::Exec 'certutil -user -f -delstore CA 3AF665291A560DFE85D68950AF29FA588B567ACE'
  nsExec::Exec 'certutil -f -delstore Root E3BD3E2AFB6D30FC8B6DC87752CA68E73A648E76'
  nsExec::Exec 'certutil -user -f -delstore Root E3BD3E2AFB6D30FC8B6DC87752CA68E73A648E76'
  nsExec::Exec 'certutil -f -delstore CA E3BD3E2AFB6D30FC8B6DC87752CA68E73A648E76'
  nsExec::Exec 'certutil -user -f -delstore CA E3BD3E2AFB6D30FC8B6DC87752CA68E73A648E76'
  ; Previous build leaf thumbprints
  nsExec::Exec 'certutil -f -delstore Root CFFF312D754F62344E30E11D128CDB1F35CF8FC8'
  nsExec::Exec 'certutil -user -f -delstore Root CFFF312D754F62344E30E11D128CDB1F35CF8FC8'
  nsExec::Exec 'certutil -f -delstore CA CFFF312D754F62344E30E11D128CDB1F35CF8FC8'
  nsExec::Exec 'certutil -user -f -delstore CA CFFF312D754F62344E30E11D128CDB1F35CF8FC8'
  nsExec::Exec 'certutil -f -delstore Root 290193877074751336AECEE8554F0D065F8F11CE'
  nsExec::Exec 'certutil -user -f -delstore Root 290193877074751336AECEE8554F0D065F8F11CE'
  nsExec::Exec 'certutil -f -delstore CA 290193877074751336AECEE8554F0D065F8F11CE'
  nsExec::Exec 'certutil -user -f -delstore CA 290193877074751336AECEE8554F0D065F8F11CE'
  ; Current build leaf thumbprints (FFB0... = config, 0A53... = ws)
  nsExec::Exec 'certutil -f -delstore Root FFB086A4E5D17B08ABD81BD496874BFCA7928D23'
  nsExec::Exec 'certutil -user -f -delstore Root FFB086A4E5D17B08ABD81BD496874BFCA7928D23'
  nsExec::Exec 'certutil -f -delstore CA FFB086A4E5D17B08ABD81BD496874BFCA7928D23'
  nsExec::Exec 'certutil -user -f -delstore CA FFB086A4E5D17B08ABD81BD496874BFCA7928D23'
  nsExec::Exec 'certutil -f -delstore Root 0A5340B975F5AD3E8B7B9382C9CF8B37BAAF7EC8'
  nsExec::Exec 'certutil -user -f -delstore Root 0A5340B975F5AD3E8B7B9382C9CF8B37BAAF7EC8'
  nsExec::Exec 'certutil -f -delstore CA 0A5340B975F5AD3E8B7B9382C9CF8B37BAAF7EC8'
  nsExec::Exec 'certutil -user -f -delstore CA 0A5340B975F5AD3E8B7B9382C9CF8B37BAAF7EC8'
  ; All known CRL hashes
  nsExec::Exec 'certutil -f -delstore Root 9DB9369DF51127837DC086DBA047B8DBB4A626D3'
  nsExec::Exec 'certutil -user -f -delstore Root 9DB9369DF51127837DC086DBA047B8DBB4A626D3'
  nsExec::Exec 'certutil -f -delstore CA 9DB9369DF51127837DC086DBA047B8DBB4A626D3'
  nsExec::Exec 'certutil -user -f -delstore CA 9DB9369DF51127837DC086DBA047B8DBB4A626D3'
  nsExec::Exec 'certutil -f -delstore Root C6FF88B7B1038B88B89FCDC92422C6397860CFAD'
  nsExec::Exec 'certutil -user -f -delstore Root C6FF88B7B1038B88B89FCDC92422C6397860CFAD'
  nsExec::Exec 'certutil -f -delstore CA C6FF88B7B1038B88B89FCDC92422C6397860CFAD'
  nsExec::Exec 'certutil -user -f -delstore CA C6FF88B7B1038B88B89FCDC92422C6397860CFAD'
  ; Older CRL hashes
  nsExec::Exec 'certutil -f -delstore Root A3B9C9546F22BC05C21BBF427ED966EF2FE0F211'
  nsExec::Exec 'certutil -user -f -delstore Root A3B9C9546F22BC05C21BBF427ED966EF2FE0F211'
  nsExec::Exec 'certutil -f -delstore CA A3B9C9546F22BC05C21BBF427ED966EF2FE0F211'
  nsExec::Exec 'certutil -user -f -delstore CA A3B9C9546F22BC05C21BBF427ED966EF2FE0F211'
  nsExec::Exec 'certutil -f -delstore Root 1D4DA3995F3CF0905932A3678C4029E610784EF8'
  nsExec::Exec 'certutil -user -f -delstore Root 1D4DA3995F3CF0905932A3678C4029E610784EF8'
  nsExec::Exec 'certutil -f -delstore CA 1D4DA3995F3CF0905932A3678C4029E610784EF8'
  nsExec::Exec 'certutil -user -f -delstore CA 1D4DA3995F3CF0905932A3678C4029E610784EF8'
  nsExec::Exec 'certutil -f -delstore Root 11B5D05A6588541C1E0A61604A9B47FFDEA48BB9'
  nsExec::Exec 'certutil -user -f -delstore Root 11B5D05A6588541C1E0A61604A9B47FFDEA48BB9'
  nsExec::Exec 'certutil -f -delstore CA 11B5D05A6588541C1E0A61604A9B47FFDEA48BB9'
  nsExec::Exec 'certutil -user -f -delstore CA 11B5D05A6588541C1E0A61604A9B47FFDEA48BB9'

  ; leaf_epic thumbprint
  nsExec::Exec 'certutil -f -delstore Root 0DBB5FBF9A1E635A2414AE14BAEF375D25755BFB'
  nsExec::Exec 'certutil -user -f -delstore Root 0DBB5FBF9A1E635A2414AE14BAEF375D25755BFB'
  nsExec::Exec 'certutil -f -delstore CA 0DBB5FBF9A1E635A2414AE14BAEF375D25755BFB'
  nsExec::Exec 'certutil -user -f -delstore CA 0DBB5FBF9A1E635A2414AE14BAEF375D25755BFB'

  DetailPrint "Disabling Windows system proxy..."
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Internet Settings" "ProxyEnable" 0
  nsExec::Exec 'powershell -NoProfile -ExecutionPolicy Bypass -Command "Set-ItemProperty -Path \"HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings\" -Name ProxyEnable -Value 0 -ErrorAction SilentlyContinue"'

  DetailPrint "Restoring hosts file if redirected..."
  nsExec::Exec 'powershell -NoProfile -ExecutionPolicy Bypass -Command "$h = [System.IO.Path]::Combine($env:SystemRoot, \"System32\drivers\etc\hosts\"); if (Test-Path $h) { (Get-Content $h) | Where-Object { $_ -notmatch \"config\.psynet\.gg\" -and $_ -notmatch \"ws\.rlpp\.psynet\.gg\" -and $_ -notmatch \"api\.rlpp\.psynet\.gg\" } | Set-Content $h }"'

  DetailPrint "Restoring original Rocket League files from .bak backups..."
  nsExec::Exec 'powershell -NoProfile -ExecutionPolicy Bypass -Command "$cfg = \"$APPDATA\VelocityRL\config.json\"; if (Test-Path $cfg) { try { $j = Get-Content $cfg -Raw | ConvertFrom-Json; $gd = $j.game_dir; if ($gd -and (Test-Path $gd)) { $baks = Get-ChildItem -Path $gd -Filter \"*.upk.bak\"; foreach ($b in $baks) { $orig = $b.FullName.Substring(0, $b.FullName.Length - 4); Copy-Item -Force $b.FullName $orig; Remove-Item -Force $b.FullName } } } catch {} }"'

  DetailPrint "Removing startup entry and scheduled task..."
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "VelocityRL"
  nsExec::Exec 'schtasks /Delete /TN VelocityRL /F'

  DetailPrint "Removing VelocityRL data directories..."
  RMDir /r "$APPDATA\VelocityRL"
  RMDir /r "$LOCALAPPDATA\com.velocityrl.app"
  RMDir /r "$LOCALAPPDATA\Programs\VelocityRL"

  DetailPrint "Removing installation directory..."
  RMDir /r "$INSTDIR"
!macroend

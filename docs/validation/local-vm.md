# Local Windows 11 validation environment

The user authorized a disposable local VM with about 4 GB RAM and roughly 40 GB of host storage, without formatting this PC or enabling Windows features. Windows 11 was selected from Microsoft's standard public ISO download, with no evaluation registration.

Workspace: `%LOCALAPPDATA%\DashletValidationVM`, separate from the installed Dashlet app and repository. Portable QEMU 11.1.0 was unpacked from the Windows provider linked by QEMU's download page. Its published SHA-512 matched. 7-Zip 26.06 was administratively extracted from the official MSI after checking the GitHub release digest; the QEMU installer was unpacked rather than installed. No USB, physical disk or host folder was attached to a guest.

The official English x64 Windows 11 image `Windows11_Client_x64_en-us_26300_9457.iso` downloaded successfully. SHA-256 matches Microsoft's published `BD4307DF32BC8AF33B39CCECB1174AEB345386630F89A2B86C7A4E36B55EA650`. The [media evidence](milestone-5-evidence/windows11-iso.json) records size and verification time. This is media validation, not a passed Windows/Dashlet installation test.

An empty provisional 32 GiB QCOW2 disk file was created (197,120 bytes at inspection); no OS has booted. The portable QEMU executable runs and lists TCG support, but `-tpmdev help` returns an unsupported-option error. A standard Windows 11 VM requires TPM 2.0 and at least 64 GB of virtual storage. The provisional disk therefore is not a completed Windows 11 configuration. A larger sparse virtual capacity would grow as used; actual host storage must remain within the agreed budget.

The user selected **VirtualBox with a TPM-capable VM** and authorized installation of its host software/drivers. Only the core application is planned; optional USB, bridged/host-only networking and Python components are excluded. Installation and guest validation remain pending. Windows features will remain unchanged. No requirements bypass has been applied.

Windows 11 includes WebView2, so a clean installation on this selected image covers the runtime-present case. A genuine runtime-absent/bootstrapper case still requires separate evidence; registry-only simulation would not establish it.

Sources: [Microsoft ISO download](https://www.microsoft.com/en-us/software-download/windows11), [Windows 11 requirements](https://learn.microsoft.com/en-us/windows/whats-new/windows-11-requirements), [QEMU Windows downloads](https://www.qemu.org/download/#windows), [7-Zip downloads](https://www.7-zip.org/download.html).

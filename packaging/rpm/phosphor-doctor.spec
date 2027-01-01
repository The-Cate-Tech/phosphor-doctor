# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Dennis Walter Godowsky
#
# RPM for RHEL 10 / Rocky 10 / AlmaLinux 10. Built offline from the vendored
# tarball, which carries this spec:
#   rpmbuild -ta phosphor-doctor-0.2.2-vendored.tar.gz
%global debug_package %{nil}
%global app_id io.github.the_cate_tech.PhosphorDoctor
# The window's libraries are recommended, not required (D16): on a server without a
# desktop, or with a broken one, the terminal program must still install and run.
%global __requires_exclude_from ^%{_libexecdir}/phosphor-doctor-window$

Name:           phosphor-doctor
Version:        0.2.2
Release:        1%{?dist}
Summary:        Finds what is wrong with a PC, explains it, and shows the repair first
# The programs also contain Rust crates under these licences; see THIRD-PARTY.md.
License:        GPL-3.0-or-later AND MIT AND (MIT OR Apache-2.0) AND (Unlicense OR MIT) AND Unicode-3.0
URL:            https://github.com/The-Cate-Tech/phosphor-doctor
Source0:        %{url}/releases/download/v%{version}/%{name}-%{version}-vendored.tar.gz

BuildRequires:  rust >= 1.92
BuildRequires:  cargo
BuildRequires:  gcc
BuildRequires:  make
BuildRequires:  pkgconfig(gtk4) >= 4.14
BuildRequires:  pkgconfig(libadwaita-1) >= 1.5
BuildRequires:  desktop-file-utils
BuildRequires:  libappstream-glib

Requires:       hicolor-icon-theme
Requires:       systemd
Requires:       polkit
Requires:       util-linux
Requires:       findutils
Requires:       iproute
# matchpathcon, getsebool; restorecon, setsebool; ausearch
Requires:       libselinux-utils
Requires:       policycoreutils
Requires:       audit
# dnf config-manager, to switch a broken source off
Requires:       dnf
Requires:       dnf-plugins-core
Recommends:     gtk4 >= 4.14
Recommends:     libadwaita >= 1.5
# GTK stops at start without it and doesn't ask for it.
Recommends:     libglvnd-gles
Recommends:     pciutils
# The internet test
Requires:       curl

%description
Reads what the PC already knows about itself and says in plain English what is
wrong: services, free space, drives, NVIDIA graphics, sound, network, updates,
SELinux, crashes. Every repair is one command, shown and explained before it
runs, and many can be taken back. Has a window and a terminal mode that works
without a desktop and over SSH. No telemetry.

%prep
%autosetup

%build
make CARGO_FLAGS="--frozen --offline"

%install
%make_install PREFIX=%{_prefix}
install -dm755 %{buildroot}%{_sharedstatedir}/phosphor-doctor

%check
cargo test --release --frozen --offline --workspace
%{buildroot}%{_bindir}/phosphor-doctor --selftest
desktop-file-validate %{buildroot}%{_datadir}/applications/%{app_id}.desktop
appstream-util validate-relax --nonet %{buildroot}%{_metainfodir}/%{app_id}.metainfo.xml

%files
%license LICENSE THIRD-PARTY.md TRADEMARKS.md
%doc docs/CONNECTOR.md README.md CHANGELOG.md DECISIONS.md PRIVACY.md SECURITY.md
%{_bindir}/phosphor-doctor
%{_libexecdir}/phosphor-doctor-window
%{_libexecdir}/phosphor-doctor-helper
%{_datadir}/polkit-1/actions/%{app_id}.policy
%{_datadir}/applications/%{app_id}.desktop
%{_metainfodir}/%{app_id}.metainfo.xml
# Tells Phosphor Local AI that Doctor is here. The folder is shared by all Phosphor apps.
%dir %{_datadir}/phosphor
%dir %{_datadir}/phosphor/tools
%{_datadir}/phosphor/tools/phosphor-doctor.json
%{_mandir}/man1/phosphor-doctor.1*
%{_datadir}/icons/hicolor/*/apps/%{app_id}.*
%dir %{_sharedstatedir}/phosphor-doctor

%changelog
* Thu Dec 31 2026 Dennis Walter Godowsky - 0.2.2-1
- phosphor-doctor open ID shows one finding, for Phosphor Help

* Thu Dec 31 2026 Dennis Walter Godowsky - 0.2.1-1
- Removing old kernels names the packages and keeps the newest two
- Check for updates asks PackageKit first

* Tue Dec 29 2026 Dennis Walter Godowsky - 0.2.0-1
- Connector for Phosphor Local AI: scan, explain, and repairs a person agrees to
- Fixes from a full read-through; see CHANGELOG.md

* Mon Dec 28 2026 Dennis Walter Godowsky - 0.1.0-1
- First release

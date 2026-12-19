%global debug_package %{nil}

Name:           turing-screen-design
Version:        %{application_version}
Release:        1
Summary:        Drag-and-drop theme editor for Turing Smart Screen Python
License:        LicenseRef-Unspecified
BuildArch:      x86_64
Source0:        %{name}-%{version}-linux-x86_64.tgz

%description
Standalone Rust and GTK4 editor for creating, importing, and exporting
Turing Smart Screen Python themes.

%prep
%setup -q -n %{name}-%{version}-linux-x86_64

%build

%install
mkdir -p "%{buildroot}"
cp -a usr "%{buildroot}/"

%files
%{_bindir}/%{name}
%{_datadir}/applications/io.github.turingscreendesign.Editor.desktop
%{_datadir}/doc/%{name}/

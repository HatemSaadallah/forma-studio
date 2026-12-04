Name:           forma-studio
Version:        %{version}
Release:        1%{?dist}
Summary:        HyperFrames-style 3D video studio on a watertight Rust 3D kernel
License:        GPL-3.0-or-later
URL:            https://github.com/HatemSaadallah/forma-studio

%define debug_package %{nil}

%description
Pure-Rust 3D modeling & video generation studio featuring WebGL2 PBR rendering,
hierarchical 3D character rigs, multi-provider TTS with word-level sync,
and a HyperFrames-style timeline with CLI tooling.

%install
mkdir -p %{buildroot}%{_bindir}
mkdir -p %{buildroot}%{_datadir}/applications
mkdir -p %{buildroot}%{_licensedir}/%{name}
install -m 755 %{_sourcedir}/forma-studio %{buildroot}%{_bindir}/forma-studio
if [ -f %{_sourcedir}/forma ]; then
  install -m 755 %{_sourcedir}/forma %{buildroot}%{_bindir}/forma
fi
if [ -f %{_sourcedir}/forma-mcp ]; then
  install -m 755 %{_sourcedir}/forma-mcp %{buildroot}%{_bindir}/forma-mcp
fi
install -m 644 %{_sourcedir}/forma-studio.desktop %{buildroot}%{_datadir}/applications/forma-studio.desktop
install -m 644 %{_sourcedir}/LICENSE %{buildroot}%{_licensedir}/%{name}/LICENSE

%files
%license LICENSE
%{_bindir}/forma-studio
%{_bindir}/forma
%{_bindir}/forma-mcp
%{_datadir}/applications/forma-studio.desktop

#!/usr/bin/env bash
set -euo pipefail
usage() {
cat <<'EOF'
NetBerry — Raspberry Pi OS / Debian 64-bit
bash scripts/setup.sh --runtime [--tools] [--install]
bash scripts/setup.sh --build
bash scripts/setup.sh --check [--build] [--tools]
bash scripts/setup.sh --observer eth0 --install

--runtime   Bibliotecas e utilitários da aplicação, via APT.
--tools     nmap, tcpdump, dig, ethtool, sqlite3 e sudo.
--build     Compilador C e bibliotecas de desenvolvimento. Rust é do usuário.
--check     Verificação local sem instalação ou acesso à internet.
--install   Instala bin/netberry (ou target/release/netberry) em /usr/local/bin.
--observer  Instala e inicia observador passivo opcional na interface indicada.
--help      Esta ajuda.

Execute como usuário normal. O plano APT exige confirmação.
Instalar NetworkManager pode afetar uma configuração de rede preexistente.
Tailscale, Responder e auxiliares v1 não são baixados ou habilitados.
O observador opcional lê apenas cabeçalhos EAPOL/MACsec.
EOF
}
runtime=false; tools=false; build=false; check=false; install=false; observer=""
(( $# )) || { usage; exit 2; }
while (( $# )); do
 case "$1" in
 --help|-h) usage;exit 0;;
 --runtime) runtime=true;;
 --tools) tools=true;;
 --build) build=true;;
 --check) check=true;;
 --install) install=true;;
 --observer) shift; (( $# )) || { echo 'Informe uma interface.' >&2;exit 2; };observer="$1";;
 *) echo "Opção desconhecida: $1" >&2;exit 2;;
 esac;shift
done
. /etc/os-release
case " ${ID:-} ${ID_LIKE:-} " in *" debian "*|*" raspbian "*) ;; *) echo 'Requer Debian ou Raspberry Pi OS.' >&2;exit 1;;esac
case "$(uname -m)/$(dpkg --print-architecture)" in aarch64/arm64) ;;x86_64/amd64) echo 'Host x86-64 de desenvolvimento; não comprova Pi físico.' >&2;;*) echo 'Requer sistema de 64 bits ARM64 ou AMD64.' >&2;exit 1;;esac
runtime_packages=(libfontconfig1 libxkbcommon0 libxkbcommon-x11-0 libx11-6 libx11-xcb1 libxcb1 libxcb-shape0 libxcb-xfixes0 libxrandr2 libxi6 libxcursor1 libxinerama1 fonts-dejavu-core xwayland iproute2 network-manager network-manager-gnome xterm xclip dnsutils)
tool_packages=(nmap tcpdump ethtool sqlite3 sudo)
build_packages=(build-essential pkg-config libfontconfig1-dev libxkbcommon-dev curl ca-certificates)
if [[ -n "$observer" ]] && [[ ! "$observer" =~ ^[[:alnum:]_][[:alnum:]_.-]{0,14}$ ]]; then echo 'Interface inválida.' >&2;exit 2;fi
if $check; then
 $install && { echo '--check não pode instalar.' >&2;exit 2; }
 [[ -z "$observer" ]] || { echo '--check não pode habilitar serviço.' >&2;exit 2; }
 missing=0; packages=("${runtime_packages[@]}")
 $tools && packages+=("${tool_packages[@]}")
 $build && packages+=("${build_packages[@]}")
 for package in "${packages[@]}";do
  if [[ "$(dpkg-query -W -f='${Status}' "$package" 2>/dev/null || true)" != 'install ok installed' ]];then echo "Falta pacote: $package";missing=1;fi
 done
 if $build;then for cmd in cargo rustc cc pkg-config;do command -v "$cmd" >/dev/null || { echo "Falta comando: $cmd";missing=1; };done;fi
 command -v nmcli >/dev/null || { echo 'Falta nmcli.';missing=1; }
 echo 'Dependências verificadas. Permissões e hardware precisam de teste no aparelho.'
 exit "$missing"
fi
(( EUID != 0 )) || { echo 'Use sua conta normal. O script chama sudo somente nas etapas administrativas.' >&2;exit 1; }
command -v sudo >/dev/null || { echo 'sudo ausente; configure administração no sistema.' >&2;exit 1; }
packages=()
$runtime && packages+=("${runtime_packages[@]}")
$tools && packages+=("${tool_packages[@]}")
$build && packages+=("${build_packages[@]}")
if (( ${#packages[@]} ));then
 echo 'Confira o plano APT antes de aceitar. Nenhum perfil de rede será editado.'
 sudo apt-get update
 sudo apt-get install --no-install-recommends "${packages[@]}"
fi
root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
if $install;then
 candidate="$root/bin/netberry"
 [[ -f "$candidate" ]] || candidate="$root/target/release/netberry"
 [[ -f "$candidate" ]] || { echo 'Executável ausente. Extraia o pacote ARM64 completo ou compile --release.' >&2;exit 1; }
 "$candidate" --version
 "$candidate" --self-test
 sudo install -m 0755 "$candidate" /usr/local/bin/netberry
 echo 'Executável instalado. Teste: netberry --demo --fullscreen'
fi
if [[ -n "$observer" ]];then
 [[ -x /usr/local/bin/netberry ]] || { echo 'Execute --install primeiro.' >&2;exit 1; }
 [[ -d "/sys/class/net/$observer" ]] || { echo "Interface $observer não existe." >&2;exit 1; }
 sudo install -m 0644 "$root/scripts/netberry-auth@.service" /etc/systemd/system/netberry-auth@.service
 sudo systemctl daemon-reload
 sudo systemctl enable --now "netberry-auth@$observer.service"
 echo "Observador iniciado. Desfazer: sudo systemctl disable --now netberry-auth@$observer.service"
fi
if $build && ! command -v cargo >/dev/null;then
cat <<'EOF'
Instale Rust com sua conta normal, sem sudo.
Baixe o instalador oficial para um arquivo e revise antes de executar.
  curl --proto '=https' --tlsv1.2 -fSLo /tmp/netberry-rustup.sh https://sh.rustup.rs
  less /tmp/netberry-rustup.sh
  sh /tmp/netberry-rustup.sh --profile minimal --default-toolchain stable
  . "$HOME/.cargo/env"
Depois compile: CARGO_BUILD_JOBS=1 cargo build --release --locked
EOF
fi
echo 'Concluído. O painel não deve ser executado como root.'
echo 'Para captura e reset, autorize sudo em um terminal com sudo -v antes de abrir o painel.'
echo 'Não é criada regra sudoers nem removida proteção do sistema.'

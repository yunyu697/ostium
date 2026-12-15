<div align="center">

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-green.svg)](https://www.gnu.org/licenses/gpl-3.0)  

**Ostium routes traffic by domain—not just IP. Each flow gets its own DNS server.**

**DNS answers populate kernel eBPF maps. Packets are steered at XDP/TC.**

**No userspace datapath. No iptables.**

> Built with Rust / eBPF.

> Ostium is a derivative of [Landscape](https://github.com/ThisSeanZhang/landscape) (GPLv3, © ThisSeanZhang and contributors), modified for this fork. Not affiliated with, or endorsed by, the upstream project.

</div>

[简体中文](./README.zh.md) | [English](./README.md) | [Documentation](https://landscape.whileaway.dev/)

## Screenshot
![Ostium Web UI](./assets/main.png)

## Architecture

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/arch-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="./assets/arch-light.svg">
  <img alt="Ostium architecture diagram" src="./assets/arch-light.svg">
</picture>

Ostium separates traffic steering into two planes:

**DNS plane (userspace).** A flow is a policy group that devices join by IP or MAC. Each flow gets its own isolated Hickory DNS server with independent cache, upstream (UDP/DoH/DoT/DoQ), and rules. DNS answers populate per-flow eBPF maps in the kernel.

**Data plane (kernel).** XDP and TC hooks read these maps to steer packets at wire speed. Packets matching a flow are steered according to its policy. Everything else passes through directly — no userspace context switch.

DNS results → eBPF flow maps → TC/XDP in-kernel steering → interface routing

DNS plane decides. Kernel enforces.

## Core Features
* DNS-driven traffic steering via eBPF — DNS answers populate per-flow kernel maps
* Fine-grained NAT — a stricter-than-symmetric NAT policy by default, with per-domain/IP full-cone NAT exceptions ([details](https://landscape.whileaway.dev/features/nat.html))
* Per-flow DNS isolation — independent cache and upstream per flow, no cross-flow leaks
* Redirect packets matching a flow into Docker containers — extend with any TProxy-compatible program
* Geo database management — DAT and TXT format support
* Full REST API — everything in the UI is scriptable

## Why Ostium

**Standard Linux, no lock-in.** Debian, Arch, openSUSE. Your distro, your rules.

**Upgrade without fear.** Single directory. Drop in a new binary, config auto-migrates. Downgrade works too.

**NAT that fits your LAN.** Full-cone NAT for BT/PT where needed, strict NAT everywhere else — domain/IP-level control, no blanket rules.

**One failure, one victim.** Per-flow DNS and traffic policies. A container goes down? Only the traffic routed through it is affected.

## Install with lkit

[Landscape Kit](https://github.com/landscape-router/landscape-kit) provides the `lkit` console and CLI for installing and managing Ostium — first-time deployment, updates, version switching, backup/restore, repair, and network takeover.

```bash
curl --proto '=https' --tlsv1.2 -fsSL https://github.com/landscape-router/landscape-kit/releases/latest/download/install.sh | sudo sh
# Or:
wget -qO- https://github.com/landscape-router/landscape-kit/releases/latest/download/install.sh | sudo sh
```

Then start the console:

```bash
sudo lkit
```

`sudo lkit` opens the interactive console. For automation, use an explicit subcommand, for example `sudo lkit --non-interactive install --password-file /root/lkit-password`. Release binaries support glibc-based Linux on `x86_64` and `aarch64`; musl distributions such as Alpine are not supported.

The manual steps below remain available if you prefer to install by hand.

### Debian package and migration

For Debian 13.x, build or install the `.deb` and use the migration tool before changing Debian releases:

```bash
sudo apt install ./landscape-router_0.29.0_amd64.deb
sudo landscape-migrate export --with-token --output /root/landscape-before-upgrade.tar.gz
sudo landscape-migrate verify /root/landscape-before-upgrade.tar.gz
```

The package declares runtime dependencies with `dpkg-shlibdeps`, checks kernel/BTF in `preinst`, warns on a major Debian upgrade through an apt hook, and never starts the service before host-network takeover. Full path: [docs/UPGRADE.en.md](./docs/UPGRADE.en.md) / [docs/UPGRADE.zh.md](./docs/UPGRADE.zh.md).

> **Manual install on a stock Linux host: Ostium must own the network stack.**
> A plain `apt install debian` box still has NetworkManager / systemd-networkd / systemd-resolved running. They keep managing the same NICs, which produces duplicate DHCP leases, two default routes, and 53-port collisions with the built-in DNS. Use the wrapper below instead of starting the binary directly — it performs a recorded, reversible host-network takeover.

### Install with host takeover (recommended for manual installs)

```bash
# binary + extracted static assets prepared locally
sudo ./scripts/install.sh --binary ./landscape-webserver --static-dir ./static
```

What it does:

1. Checks kernel ≥ 6.12 and BTF.
2. Installs the binary and frontend assets into `/root/.landscape-router`.
3. Runs `scripts/hostnet.sh takeover`: marks the target NICs unmanaged in NetworkManager, backs up and removes `systemd-networkd` configs, comments out `ifupdown` stanzas, disables `dhcpcd`, releases port 53 from `systemd-resolved`, disables `ufw`, then flushes stale IPv4 addresses/routes so Ostium can hand out its own.
4. Writes the systemd unit and starts the service.

Every change is recorded in `/var/lib/landscape-hostnet/state`, so it can be rolled back exactly.

```bash
sudo ./scripts/hostnet.sh status                 # inspect current host-side state
sudo ./scripts/hostnet.sh takeover               # takeover only (no service start)
sudo ./scripts/hostnet.sh restore                # roll back to the pre-takeover state
sudo ./scripts/uninstall.sh [--purge]            # stop service, remove unit, roll back hostnet
```

If the target NIC also carries your SSH session, takeover/restore automatically re-execs itself inside a transient systemd unit, so clearing addresses does not abort the operation. Expect a short connectivity drop while Ostium re-acquires the WAN address.

#### Stopping the service vs rolling back: restore first

Takeover points `/etc/resolv.conf` at `127.0.0.1` (DNS is served by Ostium itself). If you run `systemctl stop landscape` alone, the host instantly loses DNS and `curl`/`apt`/`ping` on names fail with "could not resolve host" — it looks like broken networking, but it is just a nameserver pointing at a listener that is gone.

Do it in this order:

```bash
systemctl stop landscape
bash scripts/hostnet.sh restore     # restores NM/networkd/ifupdown/dhcpcd/resolved/ufw and the original resolv.conf
```

`uninstall.sh` already follows this order; copy it when doing it by hand. The reverse order (restore, then stop) is fine too — restore does not depend on the service state.

#### Management access: keep it alive with static NAT while the WAN chain is on

Ostium is a router. The moment the WAN route service is enabled, the eBPF WAN chain owns the ingress path of that NIC and redirects it into the LAN, so **the host's own SSH and 443 stop answering on the WAN side**. That is the router posture, not a bug.

The only traffic that still gets through is static NAT — DNAT a WAN port to the LAN gateway address, which is the host itself. So the management ports have to map to themselves:

```bash
sudo ./scripts/hostnet.sh mgmt                    # create both keep-alive mappings (idempotent)
sudo ./scripts/hostnet.sh mgmt --mgmt-ports '22 9000'   # keep additional ports alive
```

Two mappings are created by default:

- `WAN 22 -> 192.168.5.1:22`: SSH survives on the WAN side;
- `WAN 8443 -> 192.168.5.1:443`: the UI stays reachable from the WAN side.

`install.sh` calls `mgmt` automatically once the service is up and 443 is listening, and `hostnet.sh guard` tops it up on a successful check, so a normal install needs no manual step.

> Gotcha: the eBPF NAT table is keyed by **LAN port**, so one LAN port can only carry one WAN port. Do not add `443 -> 443` as well — it overwrites `8443 -> 443` (measured: 8443 dies immediately, deleting the extra mapping restores it immediately).

Measured (Debian 13, `ens18=10.0.0.220/24`, `br-lan=192.168.5.1/24`):

| WAN chain | 22 | 443 (direct) | 8443 (NAT) | LAN client egress |
| --- | --- | --- | --- | --- |
| off | up | up | down | down |
| on | up (keep-alive mapping) | down | up | up |

The earlier "enabling the WAN chain locks me out and only the console can save me" was not the chain's fault: those two mappings were simply missing. With them in place, SSH and the UI work with the chain enabled.

#### Reaching the UI from another subnet

With the mappings above, a workstation on the WAN subnet (e.g. `10.0.0.0/24`) can simply use:

```bash
ssh root@<WAN IP>                        # 22, kept alive
https://<WAN IP>:8443                    # UI (self-signed certificate)
```

If the mappings are missing, or you prefer the LAN side, the SSH tunnel is still the fallback:

```bash
ssh -L 8443:192.168.5.1:443 root@<WAN IP>
# then open https://127.0.0.1:8443
```

> Self-check: `sudo ./scripts/hostnet.sh guard` verifies that the target NIC really got an IPv4 address and that 443 is listening, and rolls back if not. `takeover` arms this check to run 180 s later by default; disable with `--no-guard`. On success it also tops up the WAN-side management mappings.

## Quick Start

### Prerequisites

- Linux kernel ≥ 6.12 with BTF/BPF enabled, `root` privileges; non-Linux kernels (FreeBSD, macOS) are not supported
- Docker (optional, for container redirection)

### 1. Create the config directory

```bash
mkdir -p /root/.landscape-router
```

### 2. Download the release assets

- From [Releases](https://github.com/ThisSeanZhang/landscape/releases) (backend binary and frontend static assets are released separately)
  - Download `static.zip`
  - Download the `landscape-webserver` binary for your architecture
- Extract it to `/root/.landscape-router/static` (this is the default path, but it can be customized)

### 3. Start Ostium

Run as `root`:

```bash
./landscape-webserver
```

Defaults: config at `/root/.landscape-router`, HTTPS on port `443`, user/pass `root` / `root`.

Ostium can start directly without any pre-created configuration file. If you want to initialize it through `landscape_init.toml`, see the configuration guide on the documentation site.

You can check more options with `./landscape-webserver --help`.

### 4. Open the management interface

- `http://landscape.local:80` automatically redirects to HTTPS
- `https://landscape.local:443` opens the Web UI
- `https://landscape.local:443/api/docs` opens the REST API docs

## Run as a systemd Service

After confirming that the service is running correctly, you can configure it as a `systemd` service:

```ini
[Unit]
Description=Ostium

[Service]
ExecStart=/root/landscape-webserver
Restart=always
User=root
LimitMEMLOCK=infinity

[Install]
WantedBy=multi-user.target
```

Replace `ExecStart` with the actual path to your binary.

## Development

Build guide: [BUILD.md](./BUILD.md) | [BUILD.zh.md](./BUILD.zh.md)

## License

- `landscape-ebpf`: [GNU General Public License v2.0](https://www.gnu.org/licenses/old-licenses/gpl-2.0.html)
- Other parts: [GNU General Public License v3.0](https://www.gnu.org/licenses/gpl-3.0.html)

If you have suggestions or run into a problem, please open an [issue](https://github.com/ThisSeanZhang/landscape/issues).

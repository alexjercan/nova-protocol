{
  description = "A basic flake for my Bevy Game";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs?ref=nixos-unstable";
    flake-parts.url = "github:hercules-ci/flake-parts";
    rust-flake.url = "github:juspay/rust-flake";
  };

  outputs = inputs @ {flake-parts, ...}:
    flake-parts.lib.mkFlake {inherit inputs;} {
      imports = [
        # Optional: use external flake logic, e.g.
        # inputs.foo.flakeModules.default
        inputs.rust-flake.flakeModules.default
        inputs.rust-flake.flakeModules.nixpkgs
      ];
      flake = {
        # Put your original flake attributes here.
      };
      systems = ["x86_64-linux" "aarch64-linux" "aarch64-darwin" "x86_64-darwin"];
      perSystem = {
        config,
        lib,
        pkgs,
        ...
      }: let
        # Pinned to the same nightly as rust-toolchain.toml. `nightly.latest`
        # floated with the rust-overlay input, so `nix flake update` could move
        # the devshell off the toolchain CI uses without touching a single
        # tracked file. Edit both pins together.
        #
        # The PACKAGE builds with this same value (`rust-project.toolchain`
        # below), so there is still one pin here, not two: rust-flake would
        # otherwise resolve its own toolchain from rust-toolchain.toml and the
        # two could drift apart silently.
        rustNightly = pkgs.rust-bin.nightly."2026-07-03".default.override {
          extensions = ["rust-src" "clippy" "rustfmt"];
          targets = ["wasm32-unknown-unknown"];
        };

        # mdbook-mermaid 0.17.x implements mdBook's 0.5.0 preprocessor
        # protocol and warns when a newer mdBook invokes it. Keep the producer
        # and preprocessor on the same protocol so doc builds are warning-free.
        mdbook_0_5 = pkgs.rustPlatform.buildRustPackage rec {
          pname = "mdbook";
          version = "0.5.0";
          src = pkgs.fetchFromGitHub {
            owner = "rust-lang";
            repo = "mdBook";
            tag = "v${version}";
            hash = "sha256-KJhCzvwRRK8luSwLN7xNzPanL6Nzlp9+xKGIrSSdyOA=";
          };
          cargoHash = "sha256-cE9oidTX2qb6gaXOfgw3clpAZtpAzhTOfx2EHQjvaLo=";
          meta.mainProgram = "mdbook";
        };

        # The libraries the game needs AT RUN TIME - every one of them opened
        # with `dlopen`, so the linker never records them and a plain binary
        # finds none of them outside a shell that exported them. The devshell
        # exports them as LD_LIBRARY_PATH; the package wraps them onto the
        # binary. ONE list, so a library added for one is never missing from
        # the other.
        gameLibs = with pkgs; [
          udev
          alsa-lib-with-plugins
          vulkan-loader
          libx11
          libxcursor
          libxi
          libxrandr # To use the x11 feature
          libxkbcommon
          wayland # To use the wayland feature
        ];

        # The game binary alone: no assets, no libraries, no desktop entry.
        # Split out so that editing the desktop entry, the icon or the asset
        # wiring costs a second instead of a fat-LTO relink of the whole Bevy
        # graph.
        unwrapped = config.rust-project.crates."nova-protocol".crane.outputs.drv.crate;

        # Read straight out of the source tree rather than through `./assets`,
        # which is a subpath of the flake source and would drag the WHOLE
        # checkout into the package's runtime closure.
        assets = builtins.path {
          path = ./assets;
          name = "nova-protocol-assets";
        };
        credits = builtins.path {
          path = ./credits;
          name = "nova-protocol-credits";
        };
        # The site's brand mark, which is the game's only real icon: the
        # `build/` art is still bevy_game_template's placeholder bird.
        iconSvg = builtins.path {
          path = ./web/src/favicon.svg;
          name = "nova-protocol-icon.svg";
        };

        # `.nova` filetype and syntax, as a runtimepath root.
        novaNvimRuntime = builtins.path {
          path = ./tools/nvim;
          name = "nova-nvim-runtime";
        };

        # `nvim` for the devshell only. It prepends the runtime above at
        # startup and keeps the user's config, plugins and data dirs. It runs
        # the next `nvim` on PATH, so a plugin-wrapped user build still finds
        # its plugins; nixpkgs neovim is the fallback when there is none.
        novaNvim = pkgs.writeShellScriptBin "nvim" ''
          self=$(dirname "$(readlink -f "$0")")
          rest=$(printf %s "$PATH" | tr : '\n' | grep -vxF "$self" | paste -sd:)
          real=$(PATH=$rest command -v nvim || true)
          exec "''${real:-${lib.getExe pkgs.neovim}}" --cmd "set runtimepath^=${novaNvimRuntime}" "$@"
        '';

        # Hybrid RUSTC_WRAPPER: third-party deps (which Cargo never passes
        # `-C incremental` for) go through sccache for cross-worktree sharing
        # without workspace eviction; workspace crates pass `-C incremental=...`
        # and run rustc directly for fast red/green incremental rebuilds.
        # Runs rustc/sccache at NI=19 + idle I/O and caps host-wide concurrent
        # rustc jobs across all worktrees (`NOVA_RUSTC_SLOTS`, default 4) so
        # parallel agent builds stay within the 31 GiB RAM ceiling and avoid
        # thrashing swap or saturating the DRAM-less NVMe. Set
        # `NOVA_BUILD_LOCK=0` or `NOVA_BUILD_NICE=0` to opt out.
        novaRustcWrapper = pkgs.writeShellScriptBin "nova-rustc-wrapper" ''
          prio=()
          if [ "''${NOVA_BUILD_NICE:-19}" != "0" ]; then
            if command -v nice >/dev/null 2>&1; then
              prio+=(nice -n "''${NOVA_BUILD_NICE:-19}")
            fi
            if command -v ionice >/dev/null 2>&1; then
              prio+=(ionice -c 3)
            fi
          fi
          incremental=0
          probe=0
          for arg in "$@"; do
            case "$arg" in
              incremental=*|-Cincremental=*) incremental=1 ;;
              -vV|--version|--print|--print=*) probe=1 ;;
            esac
          done
          if [ "$incremental" -eq 1 ]; then
            cmd=("''${prio[@]}" "$@")
          else
            cmd=("''${prio[@]}" env -u CARGO_INCREMENTAL ${lib.getExe pkgs.sccache} "$@")
          fi
          if [ "$probe" -eq 1 ] || [ "''${NOVA_BUILD_LOCK:-1}" = "0" ] || ! command -v flock >/dev/null 2>&1; then
            exec "''${cmd[@]}"
          fi
          slots="''${NOVA_RUSTC_SLOTS:-4}"
          lock_dir="''${XDG_RUNTIME_DIR:-/tmp}"
          # Pass `-o` (`--close`) so `flock` closes its lock FD before exec:
          # otherwise `sccache`'s background daemon inherits the FD and leaks
          # the slot lock permanently after `rustc` exits.
          for ((i = 0; i < slots; i++)); do
            flock -o -E 75 -n "$lock_dir/nova-rustc-slot-$i.lock" "''${cmd[@]}"
            rc=$?
            if [ "$rc" -ne 75 ]; then
              exit "$rc"
            fi
          done
          slot=$(($$ % slots))
          exec flock -o "$lock_dir/nova-rustc-slot-$slot.lock" "''${cmd[@]}"
        '';

        # Serialize `ld.mold` links host-wide (1 active link across all
        # worktrees), run at NI=19 + idle I/O, and cap mold threads
        # (`NOVA_MOLD_THREADS`, default 4). Linking Bevy debug binaries at full
        # concurrency dumps gigabytes of dirty pages onto a DRAM-less NVMe in a
        # single burst and stalls interactive desktop reads in D-state. Set
        # `NOVA_BUILD_LOCK=0` or `NOVA_BUILD_NICE=0` to opt out.
        novaMoldWrapper = pkgs.writeShellScriptBin "ld.mold" ''
          prio=()
          if [ "''${NOVA_BUILD_NICE:-19}" != "0" ]; then
            if command -v nice >/dev/null 2>&1; then
              prio+=(nice -n "''${NOVA_BUILD_NICE:-19}")
            fi
            if command -v ionice >/dev/null 2>&1; then
              prio+=(ionice -c 3)
            fi
          fi
          threads="''${NOVA_MOLD_THREADS:-4}"
          args=(--thread-count="$threads" "$@")
          for arg in "$@"; do
            case "$arg" in
              --version|-V|--help|-h)
                args=("$@")
                break
                ;;
            esac
          done
          if [ "''${NOVA_BUILD_LOCK:-1}" != "0" ] && command -v flock >/dev/null 2>&1; then
            lock_dir="''${XDG_RUNTIME_DIR:-/tmp}"
            exec flock -o "$lock_dir/nova-mold.lock" "''${prio[@]}" ${pkgs.mold}/bin/ld.mold "''${args[@]}"
          fi
          exec "''${prio[@]}" ${pkgs.mold}/bin/ld.mold "''${args[@]}"
        '';

        desktopItem = pkgs.makeDesktopItem {
          name = "nova-protocol";
          desktopName = "Nova Protocol";
          genericName = "Space Shooter";
          comment = "A 3D space shooter game made with Bevy";
          exec = "nova-protocol";
          icon = "nova-protocol";
          terminal = false;
          categories = ["Game" "ActionGame"];
          keywords = ["space" "shooter" "bevy"];
          startupWMClass = "nova-protocol";
        };

        nova-protocol = pkgs.stdenvNoCC.mkDerivation {
          pname = "nova-protocol";
          inherit (unwrapped) version;

          dontUnpack = true;

          nativeBuildInputs = with pkgs; [makeWrapper librsvg];

          installPhase = ''
            runHook preInstall

            mkdir -p $out/share/nova-protocol
            # Symlinks, not copies: 27 MB of art that the build never rewrites,
            # and nix records the store reference through the link.
            ln -s ${assets} $out/share/nova-protocol/assets
            ln -s ${credits} $out/share/nova-protocol/credits

            # BEVY_ASSET_ROOT is the first thing bevy's `get_base_path` reads;
            # without it the reader falls back to the directory of the
            # executable, which in the store holds the binary and nothing else.
            # `--set-default` so a modder can still point a packaged build at a
            # working tree.
            makeWrapper ${unwrapped}/bin/nova-protocol $out/bin/nova-protocol \
              --set-default BEVY_ASSET_ROOT $out/share/nova-protocol \
              --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath gameLibs}

            install -Dm444 ${desktopItem}/share/applications/nova-protocol.desktop \
              -t $out/share/applications

            # A launcher reads the icon by NAME out of the hicolor theme, so
            # the sizes have to exist as files - rofi, wofi and the GTK/KDE
            # menus all resolve `Icon=nova-protocol` this way. The scalable SVG
            # alone is not enough: an icon theme with no `scalable` support
            # falls back to no icon at all.
            install -Dm444 ${iconSvg} \
              $out/share/icons/hicolor/scalable/apps/nova-protocol.svg
            for px in 16 24 32 48 64 128 256 512; do
              dir=$out/share/icons/hicolor/''${px}x''${px}/apps
              mkdir -p $dir
              rsvg-convert -w $px -h $px -o $dir/nova-protocol.png ${iconSvg}
            done

            runHook postInstall
          '';

          meta = {
            description = "A 3D space shooter game made with Bevy";
            homepage = "https://github.com/alexjercan/nova-protocol";
            license = lib.licenses.mit;
            mainProgram = "nova-protocol";
            platforms = lib.platforms.linux;
          };
        };
      in {
        rust-project = {
          toolchain = rustNightly;

          # ONLY the game. The module's default reads `workspace.members` and
          # wires a package, a doc build and an `--all-features -D warnings`
          # clippy check for each of the 24 library crates - 72 derivations,
          # none of them the game, whose Cargo.toml is the workspace ROOT and
          # therefore not a member. `nix flake check` built all of them.
          crates = lib.mkForce {
            "nova-protocol" = {
              path = ./.;
              # The wrapped package below is what `packages` should carry; the
              # bare crate would install a binary that finds no assets.
              autoWire = [];
              crane.args = {
                buildInputs = gameLibs;
                # `dist` is the profile the release workflow ships
                # (.github/workflows/release.yaml), so `nix run` gets the
                # binary a player gets: fat LTO, one codegen unit.
                CARGO_PROFILE = "dist";
                # crane runs `cargo test` in both the deps and the package
                # build. The suite needs a display, a data dir and 27 MB of
                # assets the crane source filter drops, and CI already owns it
                # (.github/workflows/ci.yaml).
                doCheck = false;
              };
              crane.extraBuildArgs.cargoExtraArgs = "--locked -p nova-protocol";
            };
          };
        };

        packages = lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          inherit nova-protocol;
          nova-protocol-unwrapped = unwrapped;
          default = nova-protocol;
        };

        apps = lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          default = {
            type = "app";
            program = lib.getExe nova-protocol;
            meta.description = "Launch Nova Protocol";
          };
        };

        devShells.default = pkgs.mkShell (rec {
          nativeBuildInputs = with pkgs; [
            openssl
            trunk
            wasm-pack
            rustNightly
            clippy
            rust-analyzer
            pkg-config
            llvmPackages.bintools
            nodejs_22 # for the web/ landing site (matches the CI setup-node version)
            samply # sampling profiler for the scenario-dispatch benchmarks
            sccache # RUSTC_WRAPPER: content-hash compile cache shared safely across worktrees
            novaRustcWrapper # routes third-party deps to sccache, incremental workspace crates to rustc
            watchexec # file-watch driver for scripts/serve-mods.sh (the mod portal has no watch mode of its own)
            xvfb-run
            ffmpeg # webm loop encoder (nova_autopilot::loops) + ffprobe for scripts/capture-web-media.sh
            p7zip # Linux fallback for inspecting the macOS release DMG before an itch.io upload
            mdbook_0_5 # developer docs: book.toml at the root, source in docs/, published at /dev/
            mdbook-mermaid # renders the book's ```mermaid fences
            # The sound-design renderers (scripts/gen-*-sfx.py). numpy carries
            # the sample buffers and the FFT; scipy.signal supplies the filter
            # design and resonator banks a layered hit needs. The NOVA OS
            # renderer stays pure stdlib and does not use this.
            (python3.withPackages (ps: with ps; [numpy scipy]))
            butler
            novaNvim # `nvim` with .nova highlighting from tools/nvim
          ] ++ lib.optionals pkgs.stdenv.hostPlatform.isLinux [novaMoldWrapper pkgs.mold];

          buildInputs = gameLibs;

          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath buildInputs;
          RUST_BACKTRACE = 1;

          # Hybrid sccache + incremental: third-party deps hit sccache (100G
          # shared across worktrees without workspace eviction), while workspace
          # crates use rustc's red/green incremental cache.
          RUSTC_WRAPPER = "nova-rustc-wrapper";
          CARGO_INCREMENTAL = "1";
          SCCACHE_CACHE_SIZE = "100G";

          # Allow 4 per-worktree Cargo jobs alongside the host-wide
          # `nova-rustc-wrapper` (4 slots) and `ld.mold` (1 slot, 4 threads,
          # NI=19 + idle I/O) locks so single builds stay brisk while parallel
          # worktrees stay within the 31 GiB RAM ceiling and avoid saturating
          # the DRAM-less NVMe or thrashing swap.
          CARGO_BUILD_JOBS = "4";

          RUST_SRC_PATH = "${rustNightly}/lib/rustlib/src/rust/library";
        } // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          # Use mold in the Linux devshell only (does not affect CI, WASM,
          # Steam, macOS, or `nix build` dist).
          CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
          CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
        });
      };
    };
}

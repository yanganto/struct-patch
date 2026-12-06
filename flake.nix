{

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-26.11-small";
    rust-overlay.url = "github:oxalica/rust-overlay";
    flake-utils.url = "github:numtide/flake-utils";
    parachutes.url = "github:yanganto/parachutes";
  };

  outputs = { self, rust-overlay, nixpkgs, flake-utils, parachutes }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        overlays = [ (import rust-overlay) parachutes.overlays.myMkShell ];
        pkgs = import nixpkgs {
          inherit system overlays;
        };

        publishScript = pkgs.writeShellScriptBin "crate-publish"
          (builtins.readFile ./nix/scripts/crate-publish.sh);
        checkNoStdScript = pkgs.writeShellScriptBin "check-no-std"
          (builtins.readFile ./nix/scripts/check-no-std.sh);
        checkComplexScript = pkgs.writeShellScriptBin "check-complex"
          (builtins.readFile ./nix/scripts/check-complex.sh);
        checkFillerScript = pkgs.writeShellScriptBin "check-filler"
          (builtins.readFile ./nix/scripts/check-filler.sh);
        checkPatchScript = pkgs.writeShellScriptBin "check-patch"
          (builtins.readFile ./nix/scripts/check-patch.sh);
        checkLeakScript = let
          script = pkgs.writeText "check-feature-leak.py" (builtins.readFile ./nix/scripts/check-feature-leak.py);
        in pkgs.writeShellScriptBin "check-feature-leak"
          ''
          if [ $# -eq 0 ]; then
            root="$(git rev-parse --show-toplevel 2>/dev/null)" ||
              { echo "check-feature-leak: not in a git repo; pass a path" >&2; exit 2; }
            set -- "$root/derive/src"
          fi
          exec ${pkgs.python3}/bin/python3 ${script} "$@"
          '';
        testScript = pkgs.writeShellScriptBin "run-test"
          (builtins.readFile ./nix/scripts/run-test.sh);
      in
      {
        devShells = {
          default = pkgs.myMkShell {
            name = "develop";
            buildInputs = with pkgs; [ rust-bin.stable.latest.minimal openssl pkg-config ];
            myScripts = [ checkComplexScript checkFillerScript checkPatchScript testScript checkLeakScript ];
          };
          ci = pkgs.myMkShell {
            name = "ci";
            buildInputs = with pkgs; [ rust-bin.stable.latest.minimal openssl pkg-config ];
            myScripts = [ publishScript checkComplexScript checkFillerScript checkPatchScript testScript checkLeakScript ];
          };
          no-std = let 
            noStdRust = pkgs.rust-bin.stable.latest.default.override {
              targets = [ "thumbv7m-none-eabi" ];
              extensions = [ "rust-src" "llvm-tools-preview" ];
            };
          in pkgs.myMkShell {
            name = "no-std";
            buildInputs = [ noStdRust pkgs.qemu ];
            myScripts = [ checkNoStdScript ];
          };
        };
          checks = {
            check-feature-leak = pkgs.runCommand "check-feature-leak" { src = self; } ''
              ${checkLeakScript}/bin/check-feature-leak $src/derive/src
              mkdir -p $out
            '';
          };
      }
    );
}

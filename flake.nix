{
  description = "Scrapyard — Yesterday's New Compute";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/9fbb54b33e91ee4ca368e35a78e0613c720600b3";
  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      each = f: nixpkgs.lib.genAttrs systems (system: f (import nixpkgs { inherit system; }));
    in {
      nixosModules.default = import ./deployment/module.nix { inherit self; };
      packages = each (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "scrapyard";
          version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
          src = pkgs.lib.cleanSourceWith { src = ./.; filter = path: type:
            let name = baseNameOf path; in !(builtins.elem name [ "deployment" "target" "export.woff2" "public" "dist" "artifacts" ".git" ]) && !(pkgs.lib.hasInfix ".sqlite3" name);
          };
          cargoLock.lockFile = ./Cargo.lock;
          postInstall = ''
            mkdir -p $out/share/scrapyard
            cp -r config static/fonts/OFL.txt docs README.md LICENSE scripts/backup.py $out/share/scrapyard/
          '';
        };
      });
      devShells = each (pkgs: { default = pkgs.mkShell {
        packages = with pkgs; [ rustc cargo rustfmt clippy gnumake git python3 stdenv.cc sqlite docker chromium restic caddy ];
      }; });
      checks = each (pkgs: {
        package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
        deployment = import ./deployment/test.nix { inherit self pkgs; };
      });
    };
}

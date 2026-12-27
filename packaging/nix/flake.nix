{
  description = "Configures keyboards, mice, headsets and controllers of many brands from a local web interface";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      each = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = each (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "allperipheral";
          version = (nixpkgs.lib.importTOML ../../Cargo.toml).package.version;
          src = ../..;
          cargoLock.lockFile = ../../Cargo.lock;
          # Optimizing the tests as the program takes several minutes more.
          checkType = "debug";
          nativeBuildInputs = [ pkgs.makeWrapper ];
          postInstall = ''
            install -Dm644 linux/60-allperipheral.rules -t $out/lib/udev/rules.d
            install -Dm644 linux/io.github.IvelianK.AllPeripheral.desktop -t $out/share/applications
            install -Dm644 assets/icon.svg $out/share/icons/hicolor/scalable/apps/allperipheral.svg
            install -Dm644 LICENSE THIRD_PARTY.md -t $out/share/doc/allperipheral
            wrapProgram $out/bin/allperipheral --suffix PATH : ${pkgs.xdg-utils}/bin
          '';
          meta = {
            homepage = "https://github.com/IvelianK/AllPeripheral";
            license = with pkgs.lib.licenses; [ gpl3Plus gpl3Only ];
            mainProgram = "allperipheral";
            platforms = systems;
          };
        };
      });

      nixosModules.default = { pkgs, ... }:
        let package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
        in {
          environment.systemPackages = [ package ];
          services.udev.packages = [ package ];
        };
    };
}

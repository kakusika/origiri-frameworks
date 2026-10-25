{
  flake-parts,
  ...
}@inputs:
flake-parts.lib.mkFlake { inherit inputs; } {
  imports = [
    ./base.nix
  ];

  perSystem =
    { pkgs, craneLib, ... }:
    {
      packages = rec {
        default = origiri-gallery;
        origiri-gallery = pkgs.callPackage ./pkgs/origiri-gallery.nix { inherit craneLib; };
      };
    };
}

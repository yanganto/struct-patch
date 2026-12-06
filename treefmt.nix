{ ... }:
{
  # Identify the project root
  projectRootFile = "flake.nix";

  # Enable specific formatters
  programs.nixfmt.enable = true;
  programs.deadnix.enable = true;

  # Custom settings or exclusions
  settings = {
    global.excludes = [ "*.lock" ];
    formatter.nixfmt.priority = 1;
  };
}

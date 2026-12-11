{ testers }:

let
  node =
    hub:
    { ... }:
    {
      imports = [ ./module.nix ];
      services.tessera = {
        enable = true;
        owner = "master";
        hub = {
          enable = hub;
          advertise = "hub";
        };
      };
      users.users.master = {
        isNormalUser = true;
        uid = 1000;
      };
      users.users.other.isNormalUser = true;
      virtualisation = {
        memorySize = 2048;
        cores = 2;
      };
    };
in
testers.nixosTest {
  name = "tessera-integration";
  nodes = {
    hub = node true;
    laptop = node false;
  };
  testScript = ''
    password = "correct horse battery"

    def tessera(machine, command, stdin=""):
        return machine.succeed(f"printf '{stdin}' | su master -c 'tessera {command}'")

    start_all()
    hub.wait_for_unit("tessera.service")
    laptop.wait_for_unit("tessera.service")
    hub.wait_for_open_port(7700)

    tessera(hub, "init", f"{password}\\n{password}\\n")
    tessera(hub, "add --title Mail --username me@example.com --url https://mail.example.com", f"{password}\\nhunter22\\nhunter22\\n")
    assert "hunter22" == tessera(hub, "get mail", f"{password}\\n")

    link = hub.succeed(f"printf '{password}\\n' | su master -c 'tessera device add' | grep -o \"tessera://[^']*\"").strip()
    tessera(laptop, f'pair "{link}" --name laptop')
    assert "Mail" in tessera(laptop, "list", f"{password}\\n")
    tessera(laptop, "edit mail --username work@example.com", f"{password}\\n")
    hub.wait_until_succeeds(f"printf '{password}\\n' | su master -c 'tessera show mail' | grep work@example.com")
    assert "laptop" in tessera(hub, "device list", f"{password}\\n")

    hub.fail("su other -c 'tessera status'")
    hub.fail("su master -c 'cat /var/lib/tessera/replica.db'")
    hub.succeed("stat -c %a /var/lib/tessera | grep -x 700")
    hub.succeed("stat -c %U /var/lib/tessera/hub.db | grep -x tessera")
    hub.succeed("systemctl show tessera -p MemorySwapMax | grep -x MemorySwapMax=0")

    hub.systemctl("restart tessera.service")
    hub.wait_for_unit("tessera.service")
    assert "hunter22" == tessera(hub, "get mail", f"{password}\\n")
    laptop.fail("printf 'wrong password\\n' | su master -c 'tessera list'")
  '';
}

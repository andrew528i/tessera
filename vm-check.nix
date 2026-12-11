{ testers }:

let
  node =
    name:
    { ... }:
    {
      imports = [ ./module.nix ];
      networking.hostName = name;
      services.tessera = {
        enable = true;
        owner = "master";
        listen = {
          enable = true;
          advertise = name;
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
    desk = node "desk";
    laptop = node "laptop";
  };
  testScript = ''
    password = "correct horse battery"

    def tessera(machine, command, stdin=""):
        return machine.succeed(f"printf '{stdin}' | su master -c 'tessera {command}'")

    start_all()
    desk.wait_for_unit("tessera.service")
    laptop.wait_for_unit("tessera.service")
    desk.wait_for_open_port(7700)
    laptop.wait_for_open_port(7700)

    tessera(desk, "init", f"{password}\\n{password}\\n")
    tessera(desk, "add --title Mail --username me@example.com --url https://mail.example.com", f"{password}\\nhunter22\\nhunter22\\n")
    assert "hunter22" == tessera(desk, "get mail", f"{password}\\n")

    link = desk.succeed(f"printf '{password}\\n' | su master -c 'tessera device add' | grep -o \"tessera://[^']*\"").strip()
    tessera(laptop, f'pair "{link}" --name laptop')
    assert "Mail" in tessera(laptop, "list", f"{password}\\n")
    tessera(laptop, "edit mail --username work@example.com", f"{password}\\n")
    desk.wait_until_succeeds(f"printf '{password}\\n' | su master -c 'tessera show mail' | grep work@example.com")
    assert "laptop" in tessera(desk, "device list", f"{password}\\n")
    assert "desk" in tessera(laptop, "device list", f"{password}\\n")

    desk.fail("su other -c 'tessera status'")
    desk.fail("su master -c 'cat /var/lib/tessera/replica.db'")
    desk.succeed("stat -c %a /var/lib/tessera | grep -x 700")
    desk.succeed("stat -c %U /var/lib/tessera/replica.db | grep -x tessera")
    desk.succeed("systemctl show tessera -p MemorySwapMax | grep -x MemorySwapMax=0")

    desk.systemctl("stop tessera.service")
    tessera(laptop, "edit mail --notes 'while desk was away'", f"{password}\\n")
    desk.systemctl("start tessera.service")
    desk.wait_for_unit("tessera.service")
    desk.wait_until_succeeds(f"printf '{password}\\n' | su master -c 'tessera show mail' | grep 'while desk was away'")
    assert "hunter22" == tessera(desk, "get mail", f"{password}\\n")
    laptop.fail("printf 'wrong password\\n' | su master -c 'tessera list'")
  '';
}

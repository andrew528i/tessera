{ testers }:

let
  node =
    name: advertise:
    { ... }:
    {
      imports = [ ./module.nix ];
      networking.hostName = name;
      services.tessera = {
        enable = true;
        owner = "master";
        listen = {
          enable = true;
          inherit advertise;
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
    desk = node "desk" "desk";
    laptop = node "laptop" null;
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
    assert "Listening: 192.168.1.2:7700" in laptop.succeed("su master -c 'tessera status'"), "a desktop without a host name offers its address on the local network"

    desk.fail("su other -c 'tessera status'")
    desk.fail("su master -c 'cat /var/lib/tessera/replica.db'")
    desk.succeed("stat -c %a /var/lib/tessera | grep -x 700")
    desk.succeed("stat -c %U /var/lib/tessera/replica.db | grep -x tessera")
    desk.succeed("systemctl show tessera -p MemorySwapMax | grep -x MemorySwapMax=0")

    desk.systemctl("stop tessera.service")
    tessera(laptop, 'edit mail --notes "while desk was away"', f"{password}\\n")
    desk.systemctl("start tessera.service")
    desk.wait_for_unit("tessera.service")
    desk.wait_until_succeeds(f"printf '{password}\\n' | su master -c 'tessera show mail' | grep 'while desk was away'")
    assert "hunter22" == tessera(desk, "get mail", f"{password}\\n")

    desk.systemctl("stop tessera.service")
    moved = laptop.succeed("ip -4 -o addr show dev eth1 | awk '{print $4}'").strip()
    laptop.succeed("ip addr add 192.168.1.77/24 dev eth1")
    laptop.succeed(f"ip addr del {moved} dev eth1")
    tessera(laptop, 'edit mail --notes "after the move"', f"{password}\\n")
    desk.systemctl("start tessera.service")
    desk.wait_for_unit("tessera.service")
    desk.wait_until_succeeds(
        f"printf '{password}\\n' | su master -c 'tessera sync' && printf '{password}\\n' | su master -c 'tessera show mail' | grep 'after the move'",
        timeout=120,
    )
    laptop.fail("printf 'wrong password\\n' | su master -c 'tessera list'")
  '';
}

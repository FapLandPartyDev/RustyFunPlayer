{
  testers,
  python3,
  pluginHost,
  util-linux,
}:
testers.runNixOSTest {
  name = "rustyfunplayer-plugin-host";
  requiredFeatures.kvm = false;
  globalTimeout = 600;

  nodes.machine = {
    users.users.rfp-test.isNormalUser = true;
    virtualisation.cores = 2;
    virtualisation.memorySize = 1536;
    virtualisation.useNixStoreImage = true;
  };

  testScript = ''
    machine.start()
    machine.wait_for_unit("multi-user.target")
    print(machine.succeed(
        "${util-linux}/bin/runuser -u rfp-test -- env "
        "RFP_DOTNET=${pluginHost.runtime}/bin/dotnet "
        "RFP_PLUGIN_HOST_DLL=${pluginHost}/lib/rfp-plugin-host/Rfp.PluginHost.dll "
        "${python3}/bin/python ${../tools/plugin_host/check.py}"
    ))
  '';
}

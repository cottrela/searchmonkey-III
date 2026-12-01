import { invoke } from '@tauri-apps/api/core';

export type NetworkSettings = {
  update_checks: boolean;
  plugin_marketplace: boolean;
  telemetry: boolean;
};

export function loadNetworkSettings(): Promise<NetworkSettings> {
  return invoke('get_network_settings');
}

export function saveNetworkSettings(settings: NetworkSettings): Promise<void> {
  return invoke('save_network_settings', { settings });
}

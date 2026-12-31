import type {
  AgyHealthResponse,
  ApplyProfileResponse,
  AuthMode,
  CliKind,
  ListBackupsResponse,
  ListProfilesResponse,
  ProbeBatchResponse,
  ProfileView,
  RestoreBackupResponse,
  StatusResponse,
} from './types';

export type QueryFn = (params: Record<string, unknown>) => Promise<unknown>;

export function createClient(query: QueryFn, workspacePath?: string) {
  const call = <T>(params: Record<string, unknown>): Promise<T> => {
    const body = workspacePath ? { workspace_path: workspacePath, ...params } : params;
    return query(body) as Promise<T>;
  };

  return {
    status: () => call<StatusResponse>({ action: 'status' }),
    listProfiles: (cli?: CliKind) =>
      call<ListProfilesResponse>(cli ? { action: 'list_profiles', cli } : { action: 'list_profiles' }),
    createProfile: (payload: Record<string, unknown>) =>
      call<{ revision: number; profile: ProfileView }>(payload),
    updateProfile: (payload: Record<string, unknown>) =>
      call<{ revision: number; profile: ProfileView }>(payload),
    duplicateProfile: (id: string, revision: number, name?: string) =>
      call<{ revision: number; profile: ProfileView }>({
        action: 'duplicate_profile',
        revision,
        id,
        ...(name ? { name } : {}),
      }),
    deleteProfile: (id: string, revision: number) =>
      call<{ revision: number; deleted_id: string }>({
        action: 'delete_profile',
        revision,
        id,
      }),
    unbindProfile: (cli: CliKind, revision: number) =>
      call<{ revision: number; cli: CliKind }>({
        action: 'unbind_profile',
        revision,
        cli,
      }),
    captureLive: (
      cli: CliKind,
      name: string,
      revision: number,
      opts: { notes?: string; mode?: AuthMode; bind_active?: boolean },
    ) =>
      call<{ revision: number; profile: ProfileView }>({
        action: 'capture_live',
        revision,
        cli,
        name,
        ...(opts.notes ? { notes: opts.notes } : {}),
        ...(opts.mode ? { mode: opts.mode } : {}),
        bind_active: Boolean(opts.bind_active),
      }),
    applyProfile: (id: string, revision: number) =>
      call<ApplyProfileResponse>({
        action: 'apply_profile',
        revision,
        id,
      }),
    listBackups: (cli?: CliKind) =>
      call<ListBackupsResponse>(cli ? { action: 'list_backups', cli } : { action: 'list_backups' }),
    restoreBackup: (backupId: string, revision: number) =>
      call<RestoreBackupResponse>({
        action: 'restore_backup',
        revision,
        backup_id: backupId,
      }),
    probeEndpoints: (cli: CliKind, profileIds: string[], authenticated: boolean) =>
      call<ProbeBatchResponse>({
        action: 'probe_endpoints',
        cli,
        profile_ids: profileIds,
        authenticated,
      }),
    agyHealth: () => call<AgyHealthResponse>({ action: 'agy_health' }),
  };
}

select exists (
  select 1 from backup_runs
  where target = 'main' and status = 'ok' and created_at > now() - make_interval(hours => $1)
) as "recent!"

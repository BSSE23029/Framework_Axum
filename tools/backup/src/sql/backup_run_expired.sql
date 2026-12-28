select id, object_key from backup_runs
where target = $1 and storage = 's3' and status = 'ok' and created_at < now() - make_interval(days => $2)
  and id not in (
    select id from backup_runs where target = $1 and storage = 's3' and status = 'ok' order by id desc limit $3
  )

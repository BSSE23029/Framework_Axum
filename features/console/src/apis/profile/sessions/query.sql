select s.id, s.device_id, d.device_uid, d.platform, s.created_at, s.id = $2 as "current!"
from sessions s join devices d on d.id = s.device_id
where s.user_id = $1 and s.revoked_at is null and s.expires_at > now()
order by s.created_at desc

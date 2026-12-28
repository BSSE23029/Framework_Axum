select id, plan_id, status, starts_at, expires_at, auto_renew
from subscriptions where tenant_id = $1 and user_id = $2 order by id desc

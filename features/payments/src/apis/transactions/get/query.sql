select id, reference, gateway, status, plan_id, subscription_id, amount_cents, currency, created_at
from transactions where tenant_id = $1 and user_id = $2 and id = $3

select s.plan_id, s.gateway, s.gateway_subscription_id, s.expires_at, s.auto_renew, p.price_cents, p.currency
from subscriptions s join payment_plans p on p.id = s.plan_id and p.tenant_id = s.tenant_id
where s.tenant_id = $1 and s.user_id = $2 and s.id = $3 and s.status = 'active'

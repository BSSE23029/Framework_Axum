select id, user_id, plan_id, amount_cents, currency, gateway, gateway_ref, status, method_id,
    subscription_id, replaces_subscription_id
from transactions where tenant_id = $1 and reference = $2 for update

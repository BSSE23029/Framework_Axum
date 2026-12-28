select duration_days, credits, grants from payment_plans where tenant_id = $1 and id = $2

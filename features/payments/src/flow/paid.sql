update transactions set status = 'paid', subscription_id = $3, payment_id = coalesce($4, payment_id),
    payment_type = coalesce($5, payment_type), updated_at = now()
where tenant_id = $1 and id = $2

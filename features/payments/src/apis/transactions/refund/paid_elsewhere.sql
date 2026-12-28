select exists (
    select 1 from transactions
    where tenant_id = $1 and subscription_id = $2 and id <> $3
        and status in ('paid', 'partially_refunded', 'refund_pending')
) as "other!"

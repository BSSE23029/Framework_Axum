select s.id as subscription_id, s.plan_id, v.key as "service!",
    (v.value ->> 'count_cap')::bigint as count_cap,
    coalesce((v.value ->> 'credits_per_use')::bigint, 0) as "credits_per_use!",
    (select count(*) from service_usage u
        -- The running period: whole plan durations stepped back from expires_at to before now.
        where u.subscription_id = s.id and u.service = v.key and u.created_at >= s.expires_at
            - make_interval(days => p.duration_days
                * ceil(extract(epoch from s.expires_at - now()) / (p.duration_days * 86400.0))::int)) as "used!"
from subscriptions s
join payment_plans p on p.id = s.plan_id and p.tenant_id = s.tenant_id
cross join lateral jsonb_each(p.services) v
where s.tenant_id = $1 and s.user_id = $2 and s.status = 'active' and s.expires_at > now()
order by s.id desc, v.key

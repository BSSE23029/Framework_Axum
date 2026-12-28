select t.sender_name, t.published_sender_name, t.subject, t.body_html, t.body_text, t.published_subject, t.published_html, t.published_text,
       coalesce(t.theme_id, c.theme_id) as theme_id, coalesce(c.active, true) as channel_active
from email_templates t
left join template_channels c on c.id = t.channel_id
where t.tenant_id = $1 and t.id = $2

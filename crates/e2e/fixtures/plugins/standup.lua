pmflow.register_chat_command({
  name = "/standup",
  description = "Generate standup summary",
  handler = function(args, ctx)
    return "Standup: shipped dashboard, watching PRJ-1238"
  end
})

pmflow.register_widget({
  id = "standup_widget",
  zone = "custom",
  title = "Standup",
  render = function(ctx)
    return { kind = "text", data = "standup ready" }
  end
})

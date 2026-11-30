# Using the dashboard

The [first draft walkthrough](../../README.md#review-your-first-draft) covers setup, import, and approval.

## Collect articles

Open **Materials** in the channel list to import a public article URL or browse collected articles and their sources.
Open **RSS feeds** to subscribe to RSS or Atom feeds, preview entries, or collect them.
Open **Web search** to preview Brave Search results for the channel topic. **Search and collect** runs a fresh search
and reports new articles, skipped duplicates, and failed URLs.

Set **RSS collection schedule** or **Web search schedule** on the corresponding page to collect at an interval in
minutes. Clear the interval to return that source to manual collection.

## Group coverage of one event

Open a material to see its assessment or ask the selected model to rate its relevance, timeliness, and interest.
**Automatic assessment** on the materials page also covers previously collected articles without ratings.
**Automatic grouping** groups assessed articles that qualify for the current channel topic.

- **Find matching event** classifies one article. Use **Needs event review** to find ambiguous matches.
  Expand a candidate to read a representative article before assigning the material.
- **Choose an existing event** lets you browse all channel events. Use **Create separate event** for a new story.
- To group a batch, select up to eight articles across pages and choose **Group selected materials**.
  Arrange the groups yourself or preview a model suggestion, then save.

If two saved events cover the same story, open the duplicate under **Events** and choose **Merge duplicate event**.
Select the event to keep, verify both IDs, and choose **Confirm merge**. This moves the articles permanently.
Check the surviving event’s evidence again. The old event link retains access to its draft history.

## Prepare and publish

In **Events**, filter by drafts awaiting review or by unconfirmed Telegram deliveries. Open an event to inspect its
articles, check the evidence, or edit and review a draft. Source links are preserved when editing and count toward the
character limit. Earlier revisions are available from **Open draft**.

Enable **Automatic draft preparation** on the events page to prepare the first draft when sources support the claim.
Use **Configure** in the channel list to set post language, writing style, character limit, and publication mode.
**Evidence policy** sets the source or score requirements for automatic publication.

1. [Set the server master key](../../back/docs/development.md#integration-credentials), then open **Integration keys**
   to save the shared Telegram bot token. This dialog also manages search and AI provider keys.
2. Grant the bot posting rights in the target Telegram channel. In the Izvod channel list, open **Telegram** and link
   the destination by username or numeric ID.
3. For a manual send, open the event's **Telegram delivery**, verify the destination and approved revision, and publish.
   If the attempt is unconfirmed, inspect the recorded Telegram chat and enter the outcome before retrying.
4. For scheduled posts, open **Schedule** in the channel list and choose weekly times in its time zone.
   The default mode requires approval. Automatic publishing also includes drafts that meet the channel's evidence
   policy. Save an empty schedule to stop scheduled posts.

See [scheduled publication](../../back/docs/development.md#scheduled-telegram-publication) for dispatch rules.

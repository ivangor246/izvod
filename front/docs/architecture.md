# Dashboard architecture

React and TypeScript render the owner workspace. Vite bundles the client and Tailwind CSS processes the stylesheet.
The Rust server serves the entry page at `/` and static files under `/assets/`. Compose builds the dashboard from the
`front/` context and copies the bundle into the app image. Requests to `/api/v1` use the same origin and session cookie.

Opening the workspace requests the channel list. A `401` opens the sign-in form. Signing in reloads the list and
signing out revokes the session on the server. Display preferences are saved in local storage. The initial language
follows the browser (Russian or English). The initial theme follows the system. Both can be changed in the header.

The channel list opens the same editor for creation and updates. A successful save updates the list with the
channel returned by the API. A rejected save keeps the form open. If a write cannot be confirmed, the owner can
reload the list to check the result. An expired session returns the owner to sign-in.

Opening publication settings loads the selected channel's current values. Saving sends the post format and includes
`auto_publish` only if the owner changed that choice. After an unconfirmed write, the editor can reload the settings.
The schedule editor reads and replaces the weekly times and their time zone in a separate request. The server
validates time zone names against PostgreSQL.

The Telegram editor reads the saved destination when opened. Linking or rechecking asks the server to verify posting
rights. Rechecking uses the stored numeric chat ID. Unlinking clears the destination for that Izvod channel.

Integration credentials are managed from the workspace header. Selecting an integration requests its configured
status. The password field is cleared on submission, on switching integrations, and on closing the dialog.
After an interrupted replacement, checking the status reveals only whether a key is stored.

The model editor reads the deployment-wide selection on opening and uses the saved response after an update.
The owner can clear the selection or explicitly probe the saved model. Editing either field disables the probe
until the form matches the saved selection again.

The materials page uses a channel-specific URL fragment. It pages by material ID and reads full article bodies
when the owner opens a record. Bodies are displayed as text, including any source markup.
After an import, the owner can open the returned material, including a duplicate from an older page.

Opening material details reads the saved assessment. A manual assessment sends one model request through the server,
then reloads the stored result with its original topic, model, and timestamp. After an unconfirmed request, the
owner can check the stored result.

The materials page has separate settings for automatic assessment and grouping. The events page controls automatic
preparation of the first draft. Each switch reads and writes only its own channel setting.

Manual classification and owner assignments reload the material and its list page. A conflict triggers a read of the
stored membership and candidates. A conflicting assignment shows the saved event alongside the conflict notice.
Expanding a candidate loads the material with the highest ID as a representative source.
An unassigned material also offers the full channel event list. The picker loads pages on demand, and
expanding an event loads its representative article. Manual attachment and singleton creation skip model inference.
The event review filter stays active across pages and uses its own pagination cursor.

Batch selection stays with the materials page across filters and pagination. The editor starts with one group per
selected article. A model preview can replace this arrangement before the owner saves. After a lost save response,
the editor keeps the submitted partition fixed for an idempotent retry.

Each channel has a list of events and a direct link to each event. Opening an event reads its member IDs.
Expanding a member fetches that article. Returning to the list in the same channel restores its filter and cursor.
To merge duplicates, the owner chooses a surviving event from the paginated channel list and confirms both IDs.
After a lost response, reading the duplicate shows the saved destination or permits a retry of the same pair.
The original event URL keeps a link to the surviving event and read-only access to the original draft history.

Opening an event also reads its saved evidence. Only an explicit check calls the model. The report displays the
server's coverage and policy result alongside the cited sources and their reporting origins. After an unconfirmed
check, reloading reads the event and report again. The channel's evidence policy is edited from the channel list.

The event’s draft dialog reads the latest revision on opening. Generating, editing and reviewing send the displayed
version to the server. The editor preserves the citation footer from that revision. After a conflict or interrupted
write, the owner can reload the latest draft and compare any local edit. Earlier revisions and their evidence
snapshots are read-only.

The delivery dialog reads the event's latest attempt. If a send is available, it shows the latest draft and the
linked destination. Publishing submits the displayed version, chat ID, and bot ID. An unconfirmed attempt refers to its
recorded chat and revision even after relinking or editing. Recording an inspection submits the attempt ID.
Refreshing after a lost response only reads saved state.

The RSS page manages subscriptions for the channel selected in Materials. Opening a preview fetches live entries
and renders feed markup as text. Collecting fetches the feed again and reports the number of new materials.
Web search uses the saved channel topic. Preview and collection each start a fresh search on explicit request.
A collection reports inserted and skipped counts and individual failed URLs. After an interrupted collection, the
owner can inspect Materials. The server skips already saved articles on retry.

RSS and web search share an interval editor. It reads and writes the selected source's schedule using whole minutes
or an explicit null for manual collection.

## Development

Use the Node.js version in `.nvmrc` and run `make install-front` from the repository root.
With the API running via `make up`, use `make dev-front` for live updates. Open the localhost URL printed by Vite.
The development server proxies API requests to the Compose host port configured by `IZVOD_PORT`.

Use `make build-front` to type-check and bundle the client. Run `make setup-browser` once, then `make test-front`
to exercise the production bundle in Chromium against controlled API responses.

The sign-in photograph shows the New York Herald pressroom in 1902, from the George Grantham Bain Collection.
The Library of Congress lists no known restrictions on publication.
[Catalog record](https://www.loc.gov/item/2004670982/)

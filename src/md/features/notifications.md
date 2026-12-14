# Notification history

The panel observes each Notify call. The sender's unique bus name and call serial
identify one delivery, even when two sessions have the same title. A notification
ID alone can refer to a replacement. Invoking the newest banner can open a
different conversation.

Hokum owns the action. It keeps a bounded set of default actions after banners
expire, without keeping the images. The client must receive ActionInvoked before
NotificationClosed. A replacement, withdrawal or dismissal invalidates the old
action. The panel asks Hokum to invoke or dismiss one delivery on a worker.

Bus identities belong to the live session. For older saved entries and entries
without a live action, bring the matching application window forward. Never run
notification text as a command. The close button must not activate the card.

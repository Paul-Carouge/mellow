<script lang="ts" module>
  import youTubeIcon from "../../../../design/brands/youtube-icon.svg?raw";

  // The mark's geometry, read from the repository's file (design/brands), its single source for the
  // clients that draw it.
  const viewBox = /viewBox="([^"]+)"/u.exec(youTubeIcon)?.[1] ?? "";
  const pathData = /\sd="([^"]+)"/u.exec(youTubeIcon)?.[1] ?? "";
</script>

<script lang="ts">
  // YouTube's own icon, unaltered in its full colours (red, the triangle showing the tab's white
  // plate), in the video's tab (design/brands/README.md): its branding rules want it next to the
  // content it attributes and linking to that content on YouTube.
  interface Props {
    href: string;
    /** The link's tooltip, "Ouvrir sur YouTube : {titre}". */
    label: string;
  }

  let { href, label }: Props = $props();
</script>

<!-- The title already opens the video for keyboards and screen readers; the mark repeats it for the pointer. -->
<a
  {href}
  target="_blank"
  rel="noopener noreferrer"
  tabindex="-1"
  aria-hidden="true"
  title={label}
  class="grid size-full place-items-center text-(--mw-component-link-preview-brand-mark-red)"
>
  <svg {viewBox} fill="currentColor" class="w-(--mw-component-link-preview-brand-mark-size) h-auto"
    ><path fill-rule="evenodd" d={pathData} /></svg
  >
</a>

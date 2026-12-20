" Vim syntax file
" Language: Nova (.nova), as tokenized by crates/nova_lang/src/lexer.rs

if exists("b:current_syntax")
  finish
endif

" Block comments nest, so a match can start far above the window.
syn sync fromstart

" Comments: `// ...` and nested `/* ... */`. Strings are matched where they
" start, so `self://` inside a string is never a comment.
syn match   novaComment "//.*$" contains=novaTodo
syn region  novaComment start="/\*" end="\*/" contains=novaComment,novaTodo
syn keyword novaTodo TODO FIXME XXX WTF contained

" Strings: escapes are \n \r \t \" \\ only; any other escape is a lex error.
syn match  novaEscape "\\[nrt\"\\]" contained
syn match  novaEscapeError "\\[^nrt\"\\]" contained
syn region novaString start=+"+ skip=+\\.+ end=+"+ end=+$+ oneline contains=novaEscape,novaEscapeError

" Numbers. `\<` keeps digits inside identifiers (`x1`) out. A unit suffix is
" `s` (duration, not followed by an identifier character) or `%` (percent).
syn match novaNumber   "\<\d[0-9_]*\>"
syn match novaFloat    "\<\d[0-9_]*\.\d[0-9_]*\>"
syn match novaDuration "\<\d[0-9_]*\%(\.\d[0-9_]*\)\=s\>"
syn match novaPercent  "\<\d[0-9_]*\%(\.\d[0-9_]*\)\=%"

syn keyword novaBoolean true false

" IDs: `base/iron_plate` (one slash, one segment each side) and `frontier/*`.
syn match novaSlashId  "\<\h\w*/\h\w*\>"
syn match novaWildcard "\<\h\w*/\*"

" Top-level declarations, always at column 0.
syn match novaDeclaration "^\%(consts\|hull_repair\|item\|section\|recipe\|research\|cargo\|asteroid\|faction_profile\|ship\|station\|job\|start_role\|encounter\|scenario\)\>"

syn match novaDeclaration "^world\>\ze\s*{"

" Handlers inside a world or scenario block, then `filter` lines.
syn match  novaHandlerKw   "\<on\>"  contained
syn match  novaEvent       "\%(\<on\s\+\)\@<=\h\w*" contained
syn match  novaHandlerMod  "\<\%(once\|label\|at\)\>" contained
syn region novaHandlerHead start="^\s*on\s" end="{"me=s-1 end="$" oneline keepend
      \ contains=novaHandlerKw,novaEvent,novaHandlerMod,novaString,novaNumber,novaFloat,novaComment
syn match  novaFilter "^\s*\zsfilter\>"

hi def link novaComment     Comment
hi def link novaTodo        Todo
hi def link novaString      String
hi def link novaEscape      SpecialChar
hi def link novaEscapeError Error
hi def link novaNumber      Number
hi def link novaFloat       Float
hi def link novaDuration    Special
hi def link novaPercent     Special
hi def link novaBoolean     Boolean
hi def link novaSlashId     Identifier
hi def link novaWildcard    Special
hi def link novaDeclaration Keyword
hi def link novaHandlerKw   Keyword
hi def link novaEvent       Function
hi def link novaHandlerMod  Keyword
hi def link novaFilter      Conditional

let b:current_syntax = "nova"

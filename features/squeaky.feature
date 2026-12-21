Feature: Deep clean
  As a developer
  I want my project taken down to what Git holds as source
  So that I get the most space back without reviewing each file

  Deep clean is Clean plus everything the project's own .gitignore matches.
  Tracked files, private files and nested repositories always stay.

  Scenario: Without Git, Deep clean is the same as Clean
    Given a folder project without Git has build output
    When the developer reviews Deep clean
    Then it offers the same folders and total as Clean

  Scenario: Personal rules
    Given personal excludes hide local files
    When the developer requests Deep clean choices
    Then those files are excluded from the choices

  Scenario: Tracked content
    Given a repository ignore rule also matches tracked content
    When the developer runs Deep clean
    Then tracked content stays in place

  Scenario: Reference checkout
    Given a hidden reference checkout contains unique work
    When the developer inspects Deep clean choices
    Then the reference checkout remains blocked

  @pa_8_1
  Scenario: A project without a first commit
    Given a project has ignore rules but no commits yet
    When I run Deep clean
    Then everything its ignore rules match is removed

  @pa_8_1
  Scenario: Any ignored folder is removed whole
    Given a repository rule ignores a folder of generated files
    When I run Deep clean
    Then the whole folder goes to the Recycle Bin in one step

  @pa_8_1
  Scenario: A mixed ignored folder keeps what must stay
    Given an ignored folder also holds a tracked file and a private settings file
    When I run Deep clean
    Then the other files in that folder are removed
    And the tracked file and the private settings file stay

  @pa_8_1
  Scenario: Everything is selected and summarised
    Given a project has files matched by its ignore rules
    When I open Deep clean
    Then every matched item is already selected
    And I see the total to be removed without a list of files
    And I can open the list in the details

  @pa_8_1
  Scenario: One click, no code
    Given I opened Deep clean
    When I confirm it
    Then the items are removed
    And I am never asked to type a code

  @pa_8_4
  Scenario: Ignored work can be restored from the Recycle Bin
    Given a project has a notes file that its ignore rules match
    When I run Deep clean
    Then the notes file is in the Recycle Bin
    And build output from the same project is deleted

  @pa_8_4
  Scenario: Nothing is removed when the Recycle Bin can't take it
    Given the Recycle Bin can't accept an ignored item
    When I run Deep clean
    Then that item stays in place
    And the result says why it was not cleaned

  @pa_8_5
  Scenario: See what goes to the Recycle Bin before confirming
    Given a project has build output and ignored temporary files
    When I review Deep clean
    Then I see how much will be deleted permanently and how much will go to the Recycle Bin

  @pa_8_5
  Scenario: Recycle ignored files in several folders together
    Given a project ignores temporary files in its root and in folders with spaces
    When I confirm Deep clean once
    Then the ignored temporary files go to the Recycle Bin
    And my other files stay in place

  Scenario: Review several generated and ignored folders together
    Given a checkout has build output, ignored temporary folders and private files
    When I open Deep clean from the project menu
    Then one review offers the build output and eligible temporary folders
    And private files and nested repositories stay protected
    And opening the review leaves the checkout unchanged

  @pa_8_8
  Scenario: Reopen an unchanged cleanup review
    Given I reviewed Deep clean and left the project unchanged
    When I open Deep clean again
    Then the review identifies the saved results
    And I can check the project again before confirming

  @pa_8_8
  Scenario: Work changes after a saved review opens
    Given I reopened a saved cleanup review
    And a selected folder has since gained a tracked file
    When I confirm cleanup
    Then the folder stays in place
    And I am asked to review the changes

  @pa_8_8
  Scenario: A build runs while Projectarium is closed
    Given a build changed a dependency folder while Projectarium was closed
    When I review the project after reopening Projectarium
    Then the review shows the updated folder size

  @pa_8_9
  Scenario: Ignored database files stay together
    Given an ignored folder contains a database, its logs and an unrelated temporary file
    When I confirm Deep clean
    Then the database and its companion files stay in place
    And only the eligible temporary file goes to the Recycle Bin

Feature: Deep clean
  As a developer
  I want to delete everything my project's .gitignore matches in one step
  So that I get the most space back without reviewing each file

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
